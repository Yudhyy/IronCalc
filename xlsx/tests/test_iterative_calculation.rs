#![allow(clippy::unwrap_used)]
#![allow(clippy::panic)]

use std::io::{Cursor, Read, Write};

use ironcalc::export::save_xlsx_to_writer;
use ironcalc::import::{load_from_xlsx, load_from_xlsx_bytes};
use ironcalc_base::cell::CellValue;
use ironcalc_base::types::{Cell, FormulaValue, IterativeCalculation};
use ironcalc_base::Model;

fn round_trip(model: &Model) -> Model<'static> {
    let cursor = save_xlsx_to_writer(model, Cursor::new(Vec::new())).unwrap();
    load_from_xlsx_bytes(&cursor.into_inner(), "model", "en", "UTC", "en").unwrap()
}

fn number(model: &Model, cell: &str) -> f64 {
    match model.get_cell_value_by_ref(cell).unwrap() {
        CellValue::Number(n) => n,
        other => panic!("expected a number in {cell}, got {other:?}"),
    }
}

#[test]
fn settings_survive_saving_and_loading() {
    let mut model = Model::new_empty("model", "en", "UTC", "en").unwrap();
    model.set_iterative_calculation(true, 50, 0.0001).unwrap();
    let loaded = round_trip(&model);
    assert_eq!(
        loaded.get_iterative_calculation(),
        IterativeCalculation {
            enabled: true,
            maximum_iterations: 50,
            maximum_change: 0.0001,
        }
    );
}

#[test]
fn default_settings_survive_saving_and_loading() {
    let model = Model::new_empty("model", "en", "UTC", "en").unwrap();
    let loaded = round_trip(&model);
    assert_eq!(
        loaded.get_iterative_calculation(),
        IterativeCalculation::default()
    );
}

#[test]
fn a_file_without_iteration_settings_loads_with_the_defaults() {
    let model = load_from_xlsx("tests/example.xlsx", "en", "UTC", "en").unwrap();
    assert_eq!(
        model.get_iterative_calculation(),
        IterativeCalculation::default()
    );
}

#[test]
fn a_saved_cycle_settles_after_loading() {
    let mut model = Model::new_empty("model", "en", "UTC", "en").unwrap();
    model
        .set_user_input(0, 1, 1, "=B1/2+10".to_string())
        .unwrap();
    model.set_user_input(0, 1, 2, "=A1+5".to_string()).unwrap();
    model.set_iterative_calculation(true, 100, 1e-9).unwrap();
    let mut loaded = round_trip(&model);
    loaded.evaluate();
    assert!((number(&loaded, "Sheet1!A1") - 25.0).abs() < 1e-6);
    assert!((number(&loaded, "Sheet1!B1") - 30.0).abs() < 1e-6);
}

/// An empty workbook saved with its `calcPr` replaced by `calc_pr`, then loaded
fn load_with_calc_pr(calc_pr: &str) -> Model<'static> {
    let model = Model::new_empty("model", "en", "UTC", "en").unwrap();
    let bytes = save_xlsx_to_writer(&model, Cursor::new(Vec::new()))
        .unwrap()
        .into_inner();
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for i in 0..archive.len() {
        let mut part = archive.by_index(i).unwrap();
        let name = part.name().unwrap().to_string();
        let mut content = Vec::new();
        part.read_to_end(&mut content).unwrap();
        if name == "xl/workbook.xml" {
            let xml = String::from_utf8(content).unwrap();
            assert!(xml.contains(r#"<calcPr fullCalcOnLoad="1"/>"#));
            content = xml
                .replace(r#"<calcPr fullCalcOnLoad="1"/>"#, calc_pr)
                .into_bytes();
        }
        writer
            .start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        writer.write_all(&content).unwrap();
    }
    let bytes = writer.finish().unwrap().into_inner();
    load_from_xlsx_bytes(&bytes, "model", "en", "UTC", "en").unwrap()
}

#[test]
fn settings_out_of_range_in_a_file_are_brought_into_range() {
    let default = IterativeCalculation::default();
    for (calc_pr, maximum_iterations, maximum_change) in [
        (
            r#"<calcPr iterate="true" iterateCount="7" iterateDelta="1e-5"/>"#,
            7,
            1e-5,
        ),
        (
            r#"<calcPr iterate="1" iterateCount="0"/>"#,
            1,
            default.maximum_change,
        ),
        (
            r#"<calcPr iterate="1" iterateCount="100000"/>"#,
            32767,
            default.maximum_change,
        ),
        (
            r#"<calcPr iterate="1" iterateCount="-5"/>"#,
            default.maximum_iterations,
            default.maximum_change,
        ),
        (
            r#"<calcPr iterate="1" iterateDelta="-1"/>"#,
            default.maximum_iterations,
            default.maximum_change,
        ),
        (
            r#"<calcPr iterate="1" iterateDelta="NaN"/>"#,
            default.maximum_iterations,
            default.maximum_change,
        ),
        (
            r#"<calcPr iterate="1" iterateDelta="inf"/>"#,
            default.maximum_iterations,
            default.maximum_change,
        ),
        (
            r#"<calcPr iterate="1" iterateDelta="0"/>"#,
            default.maximum_iterations,
            0.0,
        ),
    ] {
        let model = load_with_calc_pr(calc_pr);
        assert_eq!(
            model.get_iterative_calculation(),
            IterativeCalculation {
                enabled: true,
                maximum_iterations,
                maximum_change,
            },
            "{calc_pr}"
        );
    }
}

#[test]
fn default_settings_are_not_written() {
    let model = Model::new_empty("model", "en", "UTC", "en").unwrap();
    let bytes = save_xlsx_to_writer(&model, Cursor::new(Vec::new()))
        .unwrap()
        .into_inner();
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut xml = String::new();
    archive
        .by_name("xl/workbook.xml")
        .unwrap()
        .read_to_string(&mut xml)
        .unwrap();
    assert!(xml.contains(r#"<calcPr fullCalcOnLoad="1"/>"#), "{xml}");
}

#[test]
fn a_value_cached_in_a_loop_survives_saving_and_loading() {
    // A1 is spread over B1 and C1 and adds them up again: any value is a fixed
    // point. The value is only stored as the cached value of A1, as in Excel
    // models that keep an input that way. Loading evaluates the workbook
    // (`fullCalcOnLoad`), and the loop carries on from what the file holds.
    let mut model = Model::new_empty("model", "en", "UTC", "en").unwrap();
    model
        .set_user_input(0, 1, 1, "=SUM(B1:C1)".to_string())
        .unwrap();
    model.set_user_input(0, 1, 2, "=A1/2".to_string()).unwrap();
    model.set_user_input(0, 1, 3, "=A1/2".to_string()).unwrap();
    model.set_iterative_calculation(true, 100, 0.001).unwrap();
    let worksheet = model.workbook.worksheet_mut(0).unwrap();
    match worksheet.sheet_data.cell_mut(1, 1) {
        Some(Cell::CellFormula { v, .. }) => *v = FormulaValue::Number(100.0),
        other => panic!("expected a formula in A1, got {other:?}"),
    }
    let loaded = round_trip(&model);
    assert!((number(&loaded, "Sheet1!A1") - 100.0).abs() < 1e-9);
    assert!((number(&loaded, "Sheet1!B1") - 50.0).abs() < 1e-9);
}
