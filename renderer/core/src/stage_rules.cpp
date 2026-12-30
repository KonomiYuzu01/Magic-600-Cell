#include "stage_rules.h"
#include <algorithm>
#include <cmath>
#include <cstring>
#include <limits>
#include <optional>
#include <set>
#include <stdexcept>

namespace sa2::stages {
namespace {
constexpr Pass VertexPasses[] = {{"m600_eval_stage", "cs_6_2"}};
constexpr Pass FragmentPasses[] = {{"m600_fragment_ps", "ps_6_2"}};
constexpr Pass CorePasses[] = {{"m600_eval_builtin", "cs_6_2"}, {"m600_bound", "cs_6_2"}, {"m600_decide", "cs_6_2"},
                               {"m600_pass_vs", "vs_6_2"}, {"psMain", "ps_6_2"}};
constexpr char GeometryInclude[] = "#include \"geometry.hlsl\"";

// The length of the well-formed UTF-8 sequence at text[0], or 0 (overlong forms, surrogates and code points past
// U+10FFFF are not well formed).
size_t sequence(const unsigned char* text, size_t size) {
    const unsigned lead = text[0];
    if (lead < 0x80) return 1;
    size_t length = 0;
    uint32_t point = 0, least = 0;
    if ((lead & 0xE0) == 0xC0) length = 2, point = lead & 0x1F, least = 0x80;
    else if ((lead & 0xF0) == 0xE0) length = 3, point = lead & 0x0F, least = 0x800;
    else if ((lead & 0xF8) == 0xF0) length = 4, point = lead & 0x07, least = 0x10000;
    else return 0;
    if (size < length) return 0;
    for (size_t i = 1; i < length; ++i) {
        if ((text[i] & 0xC0) != 0x80) return 0;
        point = (point << 6) | (text[i] & 0x3F);
    }
    if (point < least || point > 0x10FFFF || (point >= 0xD800 && point <= 0xDFFF)) return 0;
    return length;
}

bool identifier_char(char c) {
    return (c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z') || (c >= '0' && c <= '9') || c == '_';
}

// Calls f with every maximal run of identifier characters in text that starts with a letter or '_', so a number such as
// 0x7FC00000u or 1e5 is never read as a name.
template<class F> void each_name(std::string_view text, F f) {
    for (size_t at = 0; at < text.size();) {
        if (!identifier_char(text[at])) {
            ++at;
            continue;
        }
        size_t end = at;
        while (end < text.size() && identifier_char(text[end])) ++end;
        if (text[at] < '0' || text[at] > '9') f(text.substr(at, end - at));
        at = end;
    }
}

// The stage text as DXC reads it without its comments, each replaced by one space, or nothing for a block comment that
// does not end. The caller refuses line splices and the backslash trigraph first, so a line comment ends at the first
// '\n' or '\r' (DXC's lexer ends it at either) and nothing can join a comment to the next line.
std::optional<std::string> without_comments(std::string_view text) {
    std::string out;
    out.reserve(text.size());
    for (size_t at = 0; at < text.size();) {
        if (text.substr(at, 2) == "//") {
            at = std::min(text.find_first_of("\r\n", at), text.size());
            out += ' ';
        } else if (text.substr(at, 2) == "/*") {
            const size_t end = text.find("*/", at + 2);
            if (end == std::string_view::npos) return std::nullopt;
            at = end + 2;
            out += ' ';
        } else {
            out += text[at++];
        }
    }
    return out;
}

// A UAV type: a stage that declares one could bind it to a register the core writes, such as the frame row that
// RPI.72's decision reads (u3).
bool writable_resource(std::string_view name) {
    return (name.size() > 2 && name.starts_with("RW") && name[2] >= 'A' && name[2] <= 'Z') || name.starts_with("RasterizerOrdered")
        || name == "AppendStructuredBuffer" || name == "ConsumeStructuredBuffer";
}

void append(std::string& out, const char* name, std::string_view text) {
    out += "#line 1 \"";
    out += name;
    out += "\"\n";
    out += text;
    if (!text.empty() && text.back() != '\n') out += '\n';
}

// Rust's float-to-integer cast: saturating, NaN to 0.
int64_t saturate(float value) {
    if (std::isnan(value)) return 0;
    if (value >= 9223372036854775807.0f) return std::numeric_limits<int64_t>::max();
    if (value <= -9223372036854775808.0f) return std::numeric_limits<int64_t>::min();
    return int64_t(value);
}

uint64_t checked_add(uint64_t a, uint64_t b) {
    if (a > std::numeric_limits<uint64_t>::max() - b) throw std::overflow_error("raster bound exceeds 64 bits");
    return a + b;
}

uint64_t checked_multiply(uint64_t a, uint64_t b) {
    if (a != 0 && b > std::numeric_limits<uint64_t>::max() / a) throw std::overflow_error("raster bound exceeds 64 bits");
    return a * b;
}
}

std::span<const Pass> passes(uint32_t kind) {
    if (kind == SA2_STAGE_VERTEX) return VertexPasses;
    if (kind == SA2_STAGE_FRAGMENT) return FragmentPasses;
    if (kind == CoreKind) return CorePasses;
    throw std::invalid_argument("unknown stage kind");
}

std::vector<std::string> arguments(const Pass& pass) {
    return {"-T", pass.profile, "-E", pass.entry, "-HV", "2021", "-Gis", "-denorm", "preserve", "-O3", "-Ges", "-WX"};
}

const char* kind_name(uint32_t kind) {
    if (kind == SA2_STAGE_VERTEX) return "vertex";
    if (kind == SA2_STAGE_FRAGMENT) return "fragment";
    if (kind == CoreKind) return "core";
    throw std::invalid_argument("unknown stage kind");
}

std::string text_refusal(const char* text, uint32_t size) {
    if (!text) return "the stage text is null";
    if (size == 0) return "the stage text is empty";
    if (size > SA2_STAGE_HLSL_MAX_BYTES) return "the stage text is longer than SA2_STAGE_HLSL_MAX_BYTES";
    const auto* bytes = reinterpret_cast<const unsigned char*>(text);
    for (size_t at = 0; at < size;) {
        if (bytes[at] == 0) return "the stage text contains a NUL byte";
        const size_t length = sequence(bytes + at, size - at);
        if (length == 0) return "the stage text is not UTF-8";
        at += length;
    }
    return {};
}

bool names_identifier(std::string_view text, std::string_view identifier) {
    for (size_t at = text.find(identifier); at != std::string_view::npos; at = text.find(identifier, at + 1)) {
        const bool before = at > 0 && identifier_char(text[at - 1]);
        const size_t end = at + identifier.size();
        const bool after = end < text.size() && identifier_char(text[end]);
        if (!before && !after) return true;
    }
    return false;
}

std::string isolation_refusal(std::string_view stage, const CoreSources& core) {
    for (size_t at = stage.find('\\'); at != std::string_view::npos; at = stage.find('\\', at + 1)) {
        const size_t next = stage.find_first_not_of(" \t\v\f", at + 1);
        if (next == std::string_view::npos || stage[next] == '\n' || stage[next] == '\r')
            return "the stage text has a line splice (a backslash that ends a line)";
    }
    if (stage.find("?\?=") != std::string_view::npos || stage.find("?\?/") != std::string_view::npos)
        return "the stage text has the trigraph for # or for a backslash";
    const auto code = without_comments(stage);
    if (!code) return "the stage text has a /* comment that does not end";
    if (code->find('#') != std::string::npos || code->find("%:") != std::string::npos)
        return "the stage text has a preprocessor directive (# or %: outside a comment)";
    if (code->find_first_of("\"'") != std::string::npos) return "the stage text has a string or character literal";
    if (code->find('\\') != std::string::npos) return "the stage text has a backslash outside a comment";
    // The m600 and M600 names of the core's sources (stages.hlsl's resources, root constants, functions and guards); of
    // these the stage text may name only the entries and the arrays buffers.
    std::set<std::string, std::less<>> reserved;
    for (const auto text : {core.geometry, core.draw, core.stages, core.product, core.styled})
        each_name(text, [&](std::string_view name) {
            if (name.starts_with("m600") || name.starts_with("M600")) reserved.emplace(name);
        });
    for (const auto contract : {"m600_vertex", "m600_fragment", "m600_vertex_arrays", "m600_fragment_arrays"}) reserved.erase(contract);
    std::string refusal;
    each_name(*code, [&](std::string_view name) {
        if (!refusal.empty()) return;
        if (name == "_Pragma" || name == "__pragma") refusal = "the stage text uses the pragma operator " + std::string(name);
        else if (writable_resource(name)) refusal = "the stage text names the writable resource type " + std::string(name);
        else if (reserved.contains(name)) refusal = "the stage text names the core identifier " + std::string(name);
    });
    return refusal;
}

// Product attachment is narrower than the C9 fixture interface. Only the checked generator uses this
// header and vocabulary. Keep the sole resource declaration and bounded loop headers literal. This
// defends composition, it does not replace checker admission or authenticate an untrusted native caller.
bool generated_stage(uint32_t kind, std::string_view source, uint32_t& words, std::string& digest, std::string* composed) {
    const auto original = source;
    const bool vertex = kind == SA2_STAGE_VERTEX;
    const std::string header = vertex ? "// m600-stage-hlsl/1 vertex " : "// m600-stage-hlsl/1 fragment ";
    if (!source.starts_with(header)) return false;
    source.remove_prefix(header.size());
    const auto id = source.substr(0, 64);
    if (id.size() != 64 || id.find_first_not_of("0123456789abcdef") != id.npos || !source.substr(64).starts_with("\n\n")) return false;
    source.remove_prefix(66);
    const std::string array = vertex ? "m600_vertex_arrays" : "m600_fragment_arrays";
    const std::string decl = "StructuredBuffer<float> " + array + " : register(" + (vertex ? "t20" : "t21") + ");\n";
    words = 0;
    size_t scan_at = 0;
    std::string scan;
    if (source.starts_with(decl)) {
        source.remove_prefix(decl.size());
        constexpr std::string_view start = "for (uint m600_j = 0u; m600_j < ";
        const auto at = source.find(start);
        if (at == source.npos) return false;
        auto n = source.substr(at + start.size());
        while (!n.empty() && n[0] >= '0' && n[0] <= '9') {
            words = words * 10 + uint32_t(n[0] - '0');
            if (words > SA2_STAGE_ARRAY_MAX) return false;
            n.remove_prefix(1);
        }
        if (!words) return false;
        scan = std::string(start) + std::to_string(words) + "u; ++m600_j)\n    {\n"
            "        if (m600_cov == 0u && !isfinite(" + array + "[m600_j])) m600_cov = 2u;\n    }\n";
        if (!source.substr(at).starts_with(scan)) return false;
        scan_at = at;
    }
    // Apart from this exact scan only literal unrolled repeats are allowed.
    std::string body(source);
    if (words) body.replace(scan_at, scan.size(), "\n");
    for (size_t at = 0; at < body.size();) {
        const auto end = body.find('\n', at);
        if (end == body.npos) return false;
        auto line = std::string_view(body).substr(at, end - at);
        line.remove_prefix(std::min(line.size(), line.find_first_not_of(' ')));
        if (line.starts_with("[unroll] for (uint m600_i")) {
            line.remove_prefix(sizeof("[unroll] for (uint ") - 1);
            const auto space = line.find(' ');
            if (space == line.npos || space < 7 || space > 16) return false;
            const std::string name(line.substr(0, space));
            if (name.find_first_not_of("0123456789", 6) != name.npos) return false;
            const auto start = name + " = 0u; " + name + " < ";
            if (!line.starts_with(start)) return false;
            line.remove_prefix(start.size());
            if (line.empty() || line[0] < '1' || line[0] > '8' || line.substr(1) != "u; ++" + name + ")") return false;
            std::fill(body.begin() + at, body.begin() + end, ' ');
        }
        at = end + 1;
    }
    static const std::set<std::string_view> vocabulary{"struct", "precise", "float", "float3", "bool", "uint",
        "void", "if", "else", "inout", "out", "return", "true", "false", "isfinite", "asfloat", "abs",
        "sqrt", "sin", "cos", "exp2", "log2", "x", "y", "z", "w", "t", "position", "class_", "shade"};
    bool valid = source.find("//") == source.npos && source.find("/*") == source.npos;
    each_name(body, [&](std::string_view name) {
        if (vocabulary.contains(name) || name.starts_with("m_")) return;
        if (name == "m600_j" || name.starts_with("m600_i")) valid = false;
        if (!name.starts_with("m600_") || (name.ends_with("_arrays") && (name != array || !words))) valid = false;
    });
    if (valid) digest = id;
    if (valid && words && composed) {
        // Keep the generator bytes and digest. Only DXC's composed source folds this exact
        // loop into the immutable attachment's trailing flag, before any user operation.
        *composed = original;
        composed->replace(original.size() - source.size() + scan_at, scan.size(),
            "if (m600_cov == 0u && " + array + "[" + std::to_string(words) + "u] != 0.0f) m600_cov = 2u;\n");
    }
    return valid;
}

std::string compose(uint32_t kind, std::string_view stage, const CoreSources& core) {
    std::string out;
    if (kind == SA2_STAGE_VERTEX) out += "#define M600_STAGE_VERTEX 1\n";
    else if (kind == SA2_STAGE_FRAGMENT) out += "#define M600_STAGE_FRAGMENT 1\n";
    else if (kind != CoreKind) throw std::invalid_argument("unknown stage kind");
    if (kind != CoreKind) {
        if (const auto refusal = isolation_refusal(stage, core); !refusal.empty()) throw std::invalid_argument(refusal);
        const auto code = *without_comments(stage); // a name in a comment declares no buffer
        uint32_t words = 0;
        std::string digest, folded;
        generated_stage(kind, stage, words, digest, &folded);
        append(out, "stage.hlsl", folded.empty() ? stage : std::string_view(folded));
        constexpr std::pair<const char*, const char*> guards[] = {
            {"m600_vertex_arrays", "M600_VERTEX_ARRAYS_DECLARED"},
            {"m600_fragment_arrays", "M600_FRAGMENT_ARRAYS_DECLARED"}};
        for (const auto& [name, guard] : guards) {
            if (!names_identifier(code, name)) continue;
            out += "#ifndef ";
            out += guard;
            out += "\n#define ";
            out += guard;
            out += " 1\n#endif\n";
        }
    }
    if (!core.product.empty()) out += "#define M600_PRODUCT 1\n#define SA2_LAYOUT 1\n";
    append(out, "geometry.hlsl", core.geometry);
    std::string draw(core.draw);
    const size_t include = draw.find(GeometryInclude);
    if (include == std::string::npos || (include > 0 && draw[include - 1] != '\n'))
        throw std::runtime_error("draw.hlsl has no geometry include line");
    draw.erase(include, sizeof(GeometryInclude) - 1);
    append(out, "draw.hlsl", draw);
    append(out, "stages.hlsl", core.stages);
    if (!core.product.empty()) {
        auto append_file = [&](const char* name, std::string_view file, std::string_view dependency) {
            std::string body(file);
            body.erase(body.find(dependency), dependency.size());
            append(out, name, body);
        };
        append_file("product.hlsl", core.product, "#include \"draw.hlsl\"");
        append_file("styled.hlsl", core.styled, "#include \"product.hlsl\"");
    }
    return out;
}

std::string utf8_clean(std::string_view text) {
    std::string out;
    out.reserve(text.size());
    const auto* bytes = reinterpret_cast<const unsigned char*>(text.data());
    for (size_t at = 0; at < text.size();) {
        const size_t length = sequence(bytes + at, text.size() - at);
        if (length == 0) {
            out += '?';
            ++at;
        } else {
            out.append(text.data() + at, length);
            at += length;
        }
    }
    return out;
}

std::string fit_record(Json record, uint32_t capacity) {
    record["error_truncated"] = false;
    std::string text = record.dump();
    if (text.size() <= capacity) return text;
    const std::string error = record.at("error").string();
    auto boundary = [&](size_t cut) {
        while (cut > 0 && cut < error.size() && (static_cast<unsigned char>(error[cut]) & 0xC0) == 0x80) --cut;
        return cut;
    };
    record["error_truncated"] = true;
    auto size_at = [&](size_t cut) {
        record["error"] = error.substr(0, boundary(cut));
        return record.dump().size();
    };
    size_t low = 0, high = error.size();
    if (size_at(0) > capacity) throw std::runtime_error("the compile record does not fit its buffer");
    while (low < high) {
        const size_t mid = low + (high - low + 1) / 2;
        if (size_at(mid) <= capacity) low = mid;
        else high = mid - 1;
    }
    record["error"] = error.substr(0, boundary(low));
    return record.dump();
}

uint64_t extent(float low, float high, uint32_t size) {
    const int64_t limit = size;
    int64_t l = std::clamp<int64_t>(saturate(std::floor(low)), 0, limit);
    int64_t h = std::clamp<int64_t>(saturate(std::ceil(high)), 0, limit);
    if (l >= h) return 0;
    l &= ~int64_t(1);
    h = (h + 1) & ~int64_t(1);
    return uint64_t(h - l);
}

uint64_t count(uint32_t width, uint32_t height, const Triangle& triangle) {
    if (triangle.shape == Shape::CrossesNear) return uint64_t(width) * height;
    if (triangle.shape != Shape::Placed) return 0;
    for (const auto& corner : triangle.corners)
        for (float c : corner)
            if (!std::isfinite(c)) return 0;
    auto axis = [&](size_t i, uint32_t size) {
        float low = std::numeric_limits<float>::infinity(), high = -std::numeric_limits<float>::infinity();
        for (const auto& corner : triangle.corners) {
            low = std::min(low, corner[i]);
            high = std::max(high, corner[i]);
        }
        return extent(low, high, size);
    };
    return axis(0, width) * axis(1, height);
}

uint64_t bound(uint32_t width, uint32_t height, std::span<const RasterPass> passes) {
    uint64_t total = 0;
    for (const auto& pass : passes) {
        uint64_t pixels = 0;
        for (const auto& triangle : pass.triangles) pixels = checked_add(pixels, count(width, height, triangle));
        total = checked_add(total, checked_multiply(pixels, pass.samples));
    }
    return total;
}

uint64_t allowance(uint32_t width, uint32_t height, uint64_t overdraw) {
    return checked_multiply(uint64_t(width) * height, overdraw);
}

std::array<float, 2> pixel(const Clip& clip, uint32_t width, uint32_t height) {
    const float nx = clip[0] / clip[3];
    const float ny = clip[1] / clip[3];
    const float px = (nx * 0.5f + 0.5f) * float(width);
    const float py = (0.5f - ny * 0.5f) * float(height);
    return {px, py};
}

bool defined(const Clip& clip) {
    return std::isfinite(clip[0]) && std::isfinite(clip[1]) && std::isfinite(clip[2]) && std::isfinite(clip[3]);
}

Triangle classify(const std::array<Clip, 3>& clip, uint32_t width, uint32_t height) {
    Triangle triangle;
    if (!defined(clip[0]) || !defined(clip[1]) || !defined(clip[2])) return triangle;
    auto all = [&](auto beyond) { return beyond(clip[0]) && beyond(clip[1]) && beyond(clip[2]); };
    if (all([](const Clip& c) { return c[0] > c[3]; }) || all([](const Clip& c) { return c[0] < -c[3]; })
        || all([](const Clip& c) { return c[1] > c[3]; }) || all([](const Clip& c) { return c[1] < -c[3]; })
        || all([](const Clip& c) { return c[2] < 0; }) || all([](const Clip& c) { return c[2] > c[3]; })) {
        triangle.shape = Shape::Outside;
        return triangle;
    }
    for (const auto& c : clip) {
        if (c[2] < 0 || !(c[3] > 0)) {
            triangle.shape = Shape::CrossesNear;
            return triangle;
        }
    }
    triangle.shape = Shape::Placed;
    for (size_t i = 0; i < 3; ++i) triangle.corners[i] = pixel(clip[i], width, height);
    return triangle;
}

Clip record_clip(const uint32_t* words) {
    Clip clip;
    std::memcpy(clip.data(), words, sizeof(clip));
    return clip;
}

uint32_t coverage_code(const uint32_t* words) {
    return defined(record_clip(words)) ? 0u : (words[3] & 0x003FFFFFu);
}

uint64_t eval_bound(std::span<const uint32_t> words, uint32_t width, uint32_t height) {
    if (words.size() % 12 != 0) throw std::invalid_argument("an eval buffer holds whole triangles");
    uint64_t total = 0;
    for (size_t at = 0; at < words.size(); at += 12) {
        const std::array<Clip, 3> clip{record_clip(&words[at]), record_clip(&words[at + 4]), record_clip(&words[at + 8])};
        total = checked_add(total, count(width, height, classify(clip, width, height)));
    }
    return total;
}
}
