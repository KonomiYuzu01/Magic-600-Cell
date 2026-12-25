//! K2 P3. The host has to make a deliberate choice for every H-08 command, built or not.

use c600_command::Table;
use c600_shell_host::services::{needs, Needs};

#[test]
fn the_expectation_table_covers_every_command() {
    let table = Table::h08();
    for row in table.rows() {
        let need = needs(&row.id).unwrap_or_else(|| panic!("no admission rule for {}", row.id));
        let expected = match row.id.as_str() {
            "app.exit" => Needs::Unsaved,
            "file.document.save" | "file.document.save_as" | "file.document.compile" | "file.document.close" => {
                Needs::Document
            }
            _ => Needs::Opening,
        };
        assert_eq!(need, expected, "{}", row.id);
    }
    assert_eq!(needs("file.document.future"), None);
    assert_eq!(needs("tool.m.go"), Some(Needs::Opening));
}
