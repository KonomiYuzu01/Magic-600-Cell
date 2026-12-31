//! Policy table version 1 as the module host installs it (OV-5; LP6 B1 to B3, the host switch).
//!
//! [`HostPolicy`] is what a module host holds for its solving runs: `c600-check`'s shipped table, the shipped
//! manifest's module digests and research-tier modules from `c600-library`, the fork lineages the host recorded when it
//! forked (BND.19), and the shipped manifest's fixed lists. [`crate::approve_under`] admits a solver's entry in the
//! solving profile with `c600_check::admit_on` (own, imported) or `c600_check::admit_fork_under` (forked), and
//! [`crate::Ready::run_with`] installs [`HostPolicy::boundary`] on the run's boundary (`c600_run::boundary::Boundary::
//! under`), so static admission and preview admission read the same table. [`crate::Modules`] holds
//! [`HostPolicy::v1`] unless a host installs another.
//!
//! Drafts, which freeze with the module host:
//!
//! - **Shipped modules.** A closure module is shipped when its name is a shipped module's or a base-tier module's.
//!   A module whose name is a shipped module's but whose source digest is not the shipped bytes is refused with
//!   `LG3:capability.not_granted`: a solver's module never takes a shipped module's name in the solving profile, so
//!   the base tier's rulings always apply to code under a shipped name (BND.21: fail closed).
//! - **Fork lineage.** The host records a fork's lineage per forked module name ([`HostPolicy::with_lineage`]); a
//!   forked entry with no recorded lineage reads unknown and is refused (`admit_fork_under`, BND.21).
//! - **Fixed lists.** None by default. The host installs the shipped manifest's fixed entries by their list identity
//!   (`c600_run::provenance::list_identity`, [`HostPolicy::with_fixed_lists`]) and its fixed object sets by content
//!   digest ([`HostPolicy::with_fixed_object_sets`]). A pick from a fixed entry still needs the entry's block among the
//!   word's parts (BND.85); only a fixed object set has no producer to follow.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::sync::Arc;

use c600_check::{AuthorClass, DisplayRule, PolicyTable, TierItem};
use c600_digest::sha256;
use c600_run::boundary::BoundaryPolicy;

use crate::code::NOT_GRANTED;
use crate::{refuse, Closure, Refusal};

/// The shipped modules, by name and source: `c600-library`'s base and research-tier modules.
pub(crate) const SHIPPED: [(&str, &str); 21] = {
    use c600_library::research as r;
    use c600_library::*;
    [
        (MODULE, SOURCE),
        (COMPLETION_MODULE, COMPLETION_SOURCE),
        (LINALG_MODULE, LINALG_SOURCE),
        (RECIPES_MODULE, RECIPES_SOURCE),
        (PROTECTION_MODULE, PROTECTION_SOURCE),
        (SETUPS_MODULE, SETUPS_SOURCE),
        (QUADRATIC_MODULE, QUADRATIC_SOURCE),
        (TREES_MODULE, TREES_SOURCE),
        (WORD_KEYS_MODULE, WORD_KEYS_SOURCE),
        (MACROS_MODULE, MACROS_SOURCE),
        (SEEDS_MODULE, SEEDS_SOURCE),
        (ORBITS_MODULE, ORBITS_SOURCE),
        (r::SLP_MODULE, r::SLP_SOURCE),
        (r::BIGINT_MODULE, r::BIGINT_SOURCE),
        (r::FIXPOINTS_MODULE, r::FIXPOINTS_SOURCE),
        (r::FLOWS_MODULE, r::FLOWS_SOURCE),
        (r::SEARCH_MODULE, r::SEARCH_SOURCE),
        (r::RANKS_MODULE, r::RANKS_SOURCE),
        (r::FAMILIES_MODULE, r::FAMILIES_SOURCE),
        (r::MODELS_MODULE, r::MODELS_SOURCE),
        (r::PREFLIGHT_MODULE, r::PREFLIGHT_SOURCE),
    ]
};

/// Policy table version 1 with the shipped manifest a module host applies it with (OV-5).
#[derive(Clone)]
pub struct HostPolicy {
    table: Arc<PolicyTable>,
    /// The shipped manifest's modules: name and source digest.
    shipped: BTreeMap<String, [u8; 32]>,
    /// The research tier's modules (BND.64).
    research: BTreeSet<String>,
    /// Each forked module's lineage, its parent first and the shipped module it started from last (BND.19).
    lineages: BTreeMap<String, Vec<String>>,
    /// The list identities of the shipped manifest's fixed entries (`provenance::list_identity`; OV-5's fork limits;
    /// BND.54).
    fixed_lists: BTreeSet<[u8; 32]>,
    /// The content digests of the shipped manifest's fixed object sets (BND.55).
    fixed_object_sets: BTreeSet<[u8; 32]>,
}

impl HostPolicy {
    /// The shipped table with `c600-library`'s shipped modules and research tier, no recorded lineage and no fixed
    /// list.
    pub fn v1() -> HostPolicy {
        let table = PolicyTable::v3().expect("the shipped policy table loads");
        let shipped = SHIPPED.iter().map(|(name, source)| (name.to_string(), sha256(source.as_bytes()))).collect();
        let research =
            c600_library::research::research_tier_rows().into_iter().map(|row| row.module.to_string()).collect();
        HostPolicy {
            table: Arc::new(table),
            shipped,
            research,
            lineages: BTreeMap::new(),
            fixed_lists: BTreeSet::new(),
            fixed_object_sets: BTreeSet::new(),
        }
    }

    /// The same host under another version of the table: an approval that an older record names is checked under its own
    /// (BND.27, BND.28).
    pub fn with_table(mut self, table: PolicyTable) -> HostPolicy {
        self.table = Arc::new(table);
        self
    }

    /// Adds a shipped module the host vouches for by its source, such as a built-in tool's own module, to the shipped
    /// manifest.
    pub fn with_shipped(mut self, module: &str, source: &[u8]) -> HostPolicy {
        self.shipped.insert(module.to_string(), sha256(source));
        self
    }

    /// Records the lineage of the forked module `module`, its parent first (BND.19).
    pub fn with_lineage(mut self, module: &str, lineage: &[&str]) -> HostPolicy {
        self.lineages.insert(module.to_string(), lineage.iter().map(|m| m.to_string()).collect());
        self
    }

    /// Records the lineages that `other` holds beside this one's own.
    pub(crate) fn with_copies_of(mut self, other: &HostPolicy) -> HostPolicy {
        self.lineages.extend(other.lineages.clone());
        self
    }

    /// Installs the list identities (`provenance::list_identity`) of the shipped manifest's fixed entries.
    pub fn with_fixed_lists(mut self, lists: BTreeSet<[u8; 32]>) -> HostPolicy {
        self.fixed_lists = lists;
        self
    }

    /// Installs the content digests of the shipped manifest's fixed object sets.
    pub fn with_fixed_object_sets(mut self, sets: BTreeSet<[u8; 32]>) -> HostPolicy {
        self.fixed_object_sets = sets;
        self
    }

    pub fn table(&self) -> &PolicyTable {
        &self.table
    }

    /// The policy identity: the digest of the shipped table's bytes (BND.27, BND.28).
    pub fn identity(&self) -> &str {
        self.table.identity()
    }

    pub fn research(&self) -> &BTreeSet<String> {
        &self.research
    }

    /// The lineage recorded for the forked module `module`; empty when none is.
    pub fn lineage(&self, module: &str) -> Vec<&str> {
        self.lineages.get(module).map(|l| l.iter().map(String::as_str).collect()).unwrap_or_default()
    }

    /// The table as the run's boundary applies it for `author` (`c600_run::boundary::BoundaryPolicy`).
    pub fn boundary_for(&self, author: AuthorClass) -> BoundaryPolicy {
        let table = &self.table;
        BoundaryPolicy {
            identity: table.identity().to_string(),
            admitted: table.admitted().iter().map(|class| class.name().to_string()).collect(),
            withheld: AuthorClass::ALL
                .into_iter()
                .filter(|&class| table.capability(class).display == DisplayRule::NothingAfterStateRead)
                .map(|class| class.name().to_string())
                .collect(),
            state_independent_rows: table.state_independent_rows(),
            admitted_rows: table.admitted_rows_for(author),
            fixed_lists: self.fixed_lists.clone(),
            fixed_object_sets: self.fixed_object_sets.clone(),
        }
    }

    /// The table as the run's boundary applies it (`c600_run::boundary::BoundaryPolicy`), failing closed to
    /// non-privileged rows when no author class is named; a program run uses [`Self::boundary_for`].
    pub fn boundary(&self) -> BoundaryPolicy {
        self.boundary_for(AuthorClass::Unknown)
    }

    /// The closure's modules that are shipped: those under a shipped or base-tier module's name. A module under a
    /// shipped module's name whose bytes are not the shipped bytes is refused. A host asks it which part of a program is
    /// the solver's own.
    pub fn shipped_in(&self, closure: &Closure) -> Result<BTreeSet<String>, Refusal> {
        let tier: BTreeSet<&str> = self
            .table
            .base_tier()
            .iter()
            .filter_map(|entry| match &entry.item {
                TierItem::Function { module, .. } => Some(module.as_str()),
                TierItem::Row(_) => None,
            })
            .collect();
        let mut shipped = BTreeSet::new();
        for (digest, name) in &closure.names {
            match self.shipped.get(name) {
                Some(expected) if expected != digest => {
                    let detail = format!(
                        "the module `{name}` takes a shipped module's name but is not its shipped bytes (OV-5, BND.21, \
                         BND.64)"
                    );
                    return Err(refuse(NOT_GRANTED, detail));
                }
                Some(_) => {
                    shipped.insert(name.clone());
                }
                None if tier.contains(name.as_str()) => {
                    shipped.insert(name.clone());
                }
                None => {}
            }
        }
        Ok(shipped)
    }
}

impl PartialEq for HostPolicy {
    fn eq(&self, other: &Self) -> bool {
        self.identity() == other.identity()
            && self.shipped == other.shipped
            && self.research == other.research
            && self.lineages == other.lineages
            && self.fixed_lists == other.fixed_lists
            && self.fixed_object_sets == other.fixed_object_sets
    }
}

impl Eq for HostPolicy {}

impl fmt::Debug for HostPolicy {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HostPolicy")
            .field("identity", &self.identity())
            .field("shipped", &self.shipped.keys().collect::<Vec<_>>())
            .field("research", &self.research)
            .field("lineages", &self.lineages)
            .field("fixed_lists", &self.fixed_lists.len())
            .field("fixed_object_sets", &self.fixed_object_sets.len())
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every base-tier module is in the shipped manifest with its source digest, so `shipped_in`'s name-only arm never
    /// vouches for a module, a built-in entry's included, without a byte check.
    #[test]
    fn every_base_tier_module_is_shipped_with_its_digest() {
        let policy = HostPolicy::v1();
        for entry in policy.table().base_tier() {
            if let TierItem::Function { module, .. } = &entry.item {
                assert!(policy.shipped.contains_key(module), "`{module}` is in the base tier but not shipped");
            }
        }
    }
}
