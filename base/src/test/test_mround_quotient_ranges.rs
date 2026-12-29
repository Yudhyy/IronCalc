#![allow(clippy::unwrap_used)]

//! MROUND and QUOTIENT don't take a range of more than one cell, as in Excel.

use crate::test::util::new_empty_model;

fn evaluate(cell: &str, formula: &str) -> String {
    let mut model = new_empty_model();
    model._set("A1", "7");
    model._set("A2", "8");
    model._set("A3", "9");
    model._set(cell, formula);
    model.evaluate();
    model._get_text(cell)
}

#[test]
fn a_range_is_an_error_in_every_row() {
    // Row 1 is in the range and row 10 is not. The SUM values are from Excel
    for cell in ["C1", "C10"] {
        for formula in [
            "=SUM(MROUND(A1:A3,2))",
            "=SUM(QUOTIENT(A1:A3,2))",
            "=MROUND(A1:A3,2)",
            "=QUOTIENT(A1:A3,2)",
            "=MROUND(10,A1:A3)",
            "=QUOTIENT(10,A1:A3)",
            "=MROUND(INDIRECT(\"A1:A3\"),2)",
            "=QUOTIENT(INDIRECT(\"A1:A3\"),2)",
        ] {
            assert_eq!(evaluate(cell, formula), "#VALUE!", "{formula} in {cell}");
        }
    }
}

#[test]
fn a_single_cell_is_a_number() {
    for (formula, expected) in [
        ("=MROUND(A1,2)", "8"),
        ("=QUOTIENT(A1,2)", "3"),
        ("=MROUND(A1:A1,2)", "8"),
        ("=QUOTIENT(A1:A1,2)", "3"),
        ("=MROUND(INDIRECT(\"A1\"),2)", "8"),
        ("=QUOTIENT(INDIRECT(\"A1\"),2)", "3"),
        // An explicit intersection gives a single cell
        ("=MROUND(@A1:A3,2)", "8"),
        ("=QUOTIENT(@A1:A3,2)", "3"),
    ] {
        assert_eq!(evaluate("C1", formula), expected, "{formula}");
    }
}
