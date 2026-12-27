#![allow(clippy::unwrap_used)]

use ironcalc::import::load_from_xlsx;
use ironcalc_base::types::Cell;

// empty_typed_cell_issue_1692.xlsx was written by openpyxl. A3 only has a style,
// but it is written with a type: <c r="A3" s="1" t="n" />
// It was imported as the number 0, so the functions over A1:A3 counted it.
//
// The file has no cached values, so it can't be in calc_tests. Don't save it with
// Excel: that could remove the type from A3.
#[test]
fn styled_cell_without_a_value_is_not_counted() {
    let mut model =
        load_from_xlsx("tests/empty_typed_cell_issue_1692.xlsx", "en", "UTC", "en").unwrap();
    model.evaluate();

    let a3 = model.workbook.worksheet(0).unwrap().cell(3, 1).unwrap();
    assert_eq!(a3.into_owned(), Cell::EmptyCell { s: 1 });

    let expected = [
        ("AVERAGE(A1:A3)", "15"),
        ("COUNT(A1:A3)", "2"),
        ("ISBLANK(A3)", "TRUE"),
        ("MIN(A1:A3)", "10"),
    ];
    for (row, (formula, value)) in (1..).zip(expected) {
        assert_eq!(
            model.get_cell_formula(0, row, 3).unwrap(),
            Some(format!("={formula}"))
        );
        assert_eq!(
            model.get_formatted_cell_value(0, row, 3).unwrap(),
            value,
            "{formula}"
        );
    }
}
