#![allow(clippy::unwrap_used)]

//! MOD, TRUNC, CEILING and FLOOR work element by element on ranges and arrays.

use crate::test::util::new_empty_model;

/// The formulas are in rows 1, 2 and 10: the result can't depend on whether the
/// range has a cell in the row of the formula.
fn assert_in_every_row(formula: &str, expected: &str) {
    for row in [1, 2, 10] {
        let mut model = new_empty_model();
        model._set("A1", "1");
        model._set("A2", "2");
        model._set("A3", "3");
        let cell = format!("C{row}");
        model._set(&cell, formula);
        model.evaluate();
        assert_eq!(model._get_text(&cell), expected, "{formula} in {cell}");
    }
}

#[test]
fn ranges() {
    // Values from Excel
    assert_in_every_row("=SUM(MOD(A1:A3,5))", "6");
    assert_in_every_row("=SUM(TRUNC(A1:A3/7,1))", "0.7");
    assert_in_every_row("=SUM(CEILING(A1:A3,2))", "8");
    assert_in_every_row("=SUM(FLOOR(A1:A3,2))", "4");
}

#[test]
fn range_as_second_argument() {
    assert_in_every_row("=SUM(MOD(5,A1:A3))", "3");
    assert_in_every_row("=SUM(TRUNC(1.2345,A1:A3))", "3.664");
    assert_in_every_row("=SUM(CEILING(5,A1:A3))", "17");
    assert_in_every_row("=SUM(FLOOR(5,A1:A3))", "12");
}

#[test]
fn trunc_with_one_argument() {
    assert_in_every_row("=SUM(TRUNC(A1:A3*1.5))", "8");
    assert_in_every_row("=SUM(TRUNC({1.9,-1.9,3.5}))", "3");
}

#[test]
fn arrays() {
    // Value from Excel
    assert_in_every_row("=SUM(MOD({5,7},3))", "3");
    assert_in_every_row("=SUM(CEILING({1.1,2.1},1))", "5");
    assert_in_every_row("=SUM(FLOOR({1.1,2.1},1))", "3");
}

#[test]
fn an_error_is_only_in_its_element() {
    let mut model = new_empty_model();
    // Value from Excel
    model._set("A1", "=MOD({5,7},{3,0})");
    model._set("A2", "=FLOOR({5,7},{3,0})");
    model._set("A3", "=CEILING({5,7},{3,-2})");
    model._set("A4", "=TRUNC({1.5,\"x\"})");
    // CEILING takes 0 as the significance, and so does FLOOR if the number is 0
    model._set("A5", "=CEILING({5,7},{3,0})");
    model._set("A6", "=FLOOR({5,0},{3,0})");
    model.evaluate();

    assert_eq!(model._get_text("A1"), *"2");
    assert_eq!(model._get_text("B1"), *"#DIV/0!");
    assert_eq!(model._get_text("A2"), *"3");
    assert_eq!(model._get_text("B2"), *"#DIV/0!");
    assert_eq!(model._get_text("A3"), *"6");
    assert_eq!(model._get_text("B3"), *"#NUM!");
    assert_eq!(model._get_text("A4"), *"1");
    assert_eq!(model._get_text("B4"), *"#VALUE!");
    assert_eq!(model._get_text("A5"), *"6");
    assert_eq!(model._get_text("B5"), *"0");
    assert_eq!(model._get_text("A6"), *"3");
    assert_eq!(model._get_text("B6"), *"0");
}

#[test]
fn single_values_are_still_single_values() {
    let mut model = new_empty_model();
    model._set("A1", "7");
    model._set("B1", "=MOD(INDIRECT(\"A1\"),5)");
    model._set("B2", "=IF(MOD(ROW(),2)=0,\"even\",\"odd\")");
    model._set("B3", "=TRUNC(INDIRECT(\"A1\")/2)");
    model._set("B4", "=CEILING(INDIRECT(\"A1\"),2)&\"\"");
    model._set("B5", "=FLOOR(INDIRECT(\"A1\"),2)&\"\"");
    model._set("B6", "=MOD(7,0)");
    model._set("B7", "=FLOOR(7,-2)");
    model._set("B8", "=CEILING(7,-2)");
    model._set("B9", "=MOD(\"7\",TRUE)");
    model.evaluate();

    assert_eq!(model._get_text("B1"), *"2");
    assert_eq!(model._get_text("B2"), *"even");
    assert_eq!(model._get_text("B3"), *"3");
    assert_eq!(model._get_text("B4"), *"8");
    assert_eq!(model._get_text("B5"), *"6");
    assert_eq!(model._get_text("B6"), *"#DIV/0!");
    assert_eq!(model._get_text("B7"), *"#NUM!");
    assert_eq!(model._get_text("B8"), *"#NUM!");
    assert_eq!(model._get_text("B9"), *"0");
}
