//! # Data tables
//!
//! A data table (Excel's What-If Analysis > Data Table) shows what one or two
//! formulas give for a list of values of one or two input cells. Excel stores
//! one as `<f t="dataTable" ref="H60:L64" dt2D="1" r1="E23" r2="E67"/>` and
//! shows it as the array formula `{=TABLE(E23,E67)}`. IronCalc keeps it the
//! way Excel shows it: a CSE array whose formula is
//! `TABLE(row_input, column_input)`. The array does the rest: its area is
//! fixed, a part of it cannot be edited, and the references move with the
//! rows and columns inserted or deleted.
//!
//! ## Layout
//!
//! The table is the area of the array. The values and the formulas are
//! around it:
//! * `TABLE(,c)`: the values are in the column to the left, and go into `c`.
//!   The formulas are in the row above, one for each column of the table.
//! * `TABLE(r,)`: the values are in the row above, and go into `r`. The
//!   formulas are in the column to the left, one for each row of the table.
//! * `TABLE(r,c)`: the values in the row above go into `r`, the values in the
//!   column to the left go into `c`, and the one formula is in the corner,
//!   above and to the left of the table.
//!
//! ## Evaluation
//!
//! Within a pass TABLE gives what its cells already hold: a table needs the
//! whole workbook evaluated, once for each of its cases. Once the passes are
//! over (iterating or not), each table is worked out on its own:
//!
//! 1. The values are read, as the workbook has them.
//! 2. For each case the input cells are given the values of the case, in the
//!    sheet itself: every way of reading a cell sees them, the fast reads of
//!    rows of constants included, and an input cell that holds a formula
//!    reads as the value. Then the formulas are evaluated on demand, with
//!    nothing evaluated yet, so that whatever depends on the inputs is
//!    evaluated again. Outside a pass nothing restarts and nothing is put on
//!    record.
//!    In a workbook that iterates, a case iterates too.
//! 3. Every cell a case changes, input or formula, is put aside before it
//!    changes ([`WhatIf`]) and put back once the cases are done. The workbook
//!    is left as it was, the iterative calculation included, which carries on
//!    from the values the cells hold.
//! 4. The results are written into the table.
//!
//! If a formula read a cell of a table during the passes and the table
//! changed, the workbook is evaluated once more, the tables giving their new
//! values.
//!
//! ## Limits
//!
//! * A table that reads a table, itself included, reads what that table held
//!   before.
//! * In a workbook that iterates, each case iterates from the values the cells
//!   hold, which are those of the case before it. In one that does not, a
//!   loop is `#CIRC!`, and a cell found on a loop by the passes is `#CIRC!` in
//!   every case.
//! * Every evaluation works out every case of every table again, like it
//!   evaluates every formula again.

mod create;

use std::borrow::Cow;
use std::collections::HashMap;

use crate::calc_result::CalcResult;
use crate::cast::calc_result_to_array_node;
use crate::evaluation::{key, CellKey, FormulaCell, KeyBuild};
use crate::expressions::parser::{ArrayNode, Node};
use crate::expressions::token::Error;
use crate::expressions::types::CellReferenceIndex;
use crate::functions::Function;
use crate::model::Model;
use crate::types::{ArrayKind, Cell, FormulaValue};

/// The input cells of a data table.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Inputs {
    /// `TABLE(r,)`
    Row(CellReferenceIndex),
    /// `TABLE(,c)`
    Column(CellReferenceIndex),
    /// `TABLE(r,c)`
    Both {
        row: CellReferenceIndex,
        column: CellReferenceIndex,
    },
}

impl Inputs {
    fn cells(&self) -> Vec<CellReferenceIndex> {
        match *self {
            Inputs::Row(cell) | Inputs::Column(cell) => vec![cell],
            Inputs::Both { row, column } => vec![row, column],
        }
    }
}

/// A data table of the workbook: the anchor of its array, the size of the
/// array and its inputs.
#[derive(Clone, Copy, Debug)]
pub(crate) struct DataTable {
    anchor: CellReferenceIndex,
    width: i32,
    height: i32,
    inputs: Inputs,
}

impl DataTable {
    pub(crate) fn contains(&self, cell: CellReferenceIndex) -> bool {
        cell.sheet == self.anchor.sheet
            && (self.anchor.row..self.anchor.row + self.height).contains(&cell.row)
            && (self.anchor.column..self.anchor.column + self.width).contains(&cell.column)
    }

    fn at(&self, row: i32, column: i32) -> CellReferenceIndex {
        CellReferenceIndex {
            sheet: self.anchor.sheet,
            row,
            column,
        }
    }

    /// The cell in the row above the table, over column `j` of the table.
    fn above(&self, j: usize) -> CellReferenceIndex {
        self.at(self.anchor.row - 1, self.anchor.column + j as i32)
    }

    /// The cell in the column to the left of the table, next to row `i`.
    fn left_of(&self, i: usize) -> CellReferenceIndex {
        self.at(self.anchor.row + i as i32, self.anchor.column - 1)
    }

    fn size(&self) -> (usize, usize) {
        (self.width as usize, self.height as usize)
    }
}

/// One case of a data table: the values it gives the input cells, and the
/// formulas to evaluate with them, each with the position `(row, column)`
/// within the table its value goes to.
struct Case {
    values: Vec<(CellReferenceIndex, CalcResult)>,
    formulas: Vec<(CellReferenceIndex, usize, usize)>,
}

/// The cells changed while the cases of a data table are worked out, as they
/// were before: `None` where there was no cell. A cell is put aside right
/// before it changes for the first time, and only then: a cell put aside
/// later would be kept as an earlier case left it.
#[derive(Default)]
pub(crate) struct WhatIf {
    saved: HashMap<CellKey, Option<Cell>, KeyBuild>,
}

/// An input of a data table, as the formula `TABLE(row_input, column_input)`
/// at a cell gives it. For the file formats, which keep the inputs apart.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DataTableInput {
    /// There is no input on this side, like the row input of `TABLE(,A1)`.
    Missing,
    /// The input cell, on the sheet of the table.
    Cell { row: i32, column: i32 },
    /// The input cell was deleted: `#REF!`.
    Deleted,
}

/// If `node`, the formula of the cell at `(row, column)`, is the formula of a
/// data table, its row input and its column input, at least one of them not
/// [`DataTableInput::Missing`].
pub fn data_table_inputs(
    node: &Node,
    row: i32,
    column: i32,
) -> Option<(DataTableInput, DataTableInput)> {
    let Node::FunctionKind {
        kind: Function::Table,
        args,
    } = node
    else {
        return None;
    };
    let [row_input, column_input] = args.as_slice() else {
        return None;
    };
    let inputs = (
        data_table_input(row_input, row, column)?,
        data_table_input(column_input, row, column)?,
    );
    match inputs {
        (DataTableInput::Missing, DataTableInput::Missing) => None,
        inputs => Some(inputs),
    }
}

fn data_table_input(node: &Node, row: i32, column: i32) -> Option<DataTableInput> {
    match node {
        Node::EmptyArgKind => Some(DataTableInput::Missing),
        Node::ReferenceKind {
            sheet_name: None,
            absolute_row,
            absolute_column,
            row: input_row,
            column: input_column,
            ..
        } => Some(DataTableInput::Cell {
            row: if *absolute_row {
                *input_row
            } else {
                row + input_row
            },
            column: if *absolute_column {
                *input_column
            } else {
                column + input_column
            },
        }),
        Node::WrongReferenceKind { .. } | Node::ErrorKind(Error::REF) => {
            Some(DataTableInput::Deleted)
        }
        _ => None,
    }
}

fn error(cell: CellReferenceIndex, error: Error, message: &str) -> CalcResult {
    CalcResult::new_error(error, cell, message.to_string())
}

impl Model<'_> {
    /// `TABLE(row_input, column_input)`, the formula of a data table. Within a
    /// pass it gives what the table holds; the table is worked out once the
    /// passes are over. See the module documentation.
    pub(crate) fn fn_table(&mut self, args: &[Node], cell: CellReferenceIndex) -> CalcResult {
        let Some((width, height)) = self.data_table_area(cell) else {
            return error(
                cell,
                Error::VALUE,
                "TABLE is the formula of a data table, an array of its own",
            );
        };
        if let Err(error) = self.data_table_inputs(args, cell, width, height) {
            return error;
        }
        let rows = (0..height)
            .map(|i| {
                (0..width)
                    .map(|j| {
                        let position = CellReferenceIndex {
                            sheet: cell.sheet,
                            row: cell.row + i,
                            column: cell.column + j,
                        };
                        self.stored_node(position)
                    })
                    .collect()
            })
            .collect();
        CalcResult::Array(rows)
    }

    /// The size of the array at `cell` if the cell is the anchor of a CSE
    /// array whose formula is a call to TABLE, nothing else.
    fn data_table_area(&self, cell: CellReferenceIndex) -> Option<(i32, i32)> {
        let (f, r) = match self.fetch_cell(cell).as_deref() {
            Some(Cell::ArrayFormula {
                f,
                r,
                kind: ArrayKind::Cse,
                ..
            }) => (*f, *r),
            _ => return None,
        };
        let (node, _) = self
            .parsed_formulas
            .get(cell.sheet as usize)?
            .get(f as usize)?;
        match node.as_ref() {
            Node::FunctionKind {
                kind: Function::Table,
                ..
            } => Some(r),
            _ => None,
        }
    }

    /// The inputs of the data table at `anchor`, or what the whole table
    /// shows instead.
    fn data_table_inputs(
        &mut self,
        args: &[Node],
        anchor: CellReferenceIndex,
        width: i32,
        height: i32,
    ) -> Result<Inputs, CalcResult> {
        let [row_input, column_input] = args else {
            return Err(error(anchor, Error::VALUE, "TABLE takes two arguments"));
        };
        // The values and the formulas are above the table and to its left.
        if anchor.row <= 1 || anchor.column <= 1 {
            return Err(error(
                anchor,
                Error::REF,
                "A data table needs a row above it and a column to its left",
            ));
        }
        let row = self.data_table_input(row_input, anchor)?;
        let column = self.data_table_input(column_input, anchor)?;
        let inputs = match (row, column) {
            (Some(row), Some(column)) => Inputs::Both { row, column },
            (Some(row), None) => Inputs::Row(row),
            (None, Some(column)) => Inputs::Column(column),
            (None, None) => {
                return Err(error(
                    anchor,
                    Error::VALUE,
                    "A data table needs an input cell",
                ));
            }
        };
        let table = DataTable {
            anchor,
            width,
            height,
            inputs,
        };
        if inputs.cells().iter().any(|cell| table.contains(*cell)) {
            return Err(error(
                anchor,
                Error::VALUE,
                "The input cell of a data table cannot be in the table",
            ));
        }
        Ok(inputs)
    }

    fn data_table_input(
        &mut self,
        arg: &Node,
        anchor: CellReferenceIndex,
    ) -> Result<Option<CellReferenceIndex>, CalcResult> {
        if matches!(arg, Node::EmptyArgKind) {
            return Ok(None);
        }
        match self.evaluate_node_with_reference(arg, anchor) {
            CalcResult::Range { left, right } if left == right => Ok(Some(left)),
            error @ CalcResult::Error { .. } => Err(error),
            _ => Err(error(
                anchor,
                Error::VALUE,
                "The input of a data table is a single cell",
            )),
        }
    }

    /// Every data table of the workbook that has valid inputs, in natural
    /// order. A table whose inputs are not valid shows the error by itself.
    /// Only the sheets that have a TABLE formula are walked.
    pub(crate) fn data_tables(&mut self) -> Vec<DataTable> {
        let mut anchors = Vec::new();
        for (sheet, worksheet) in self.workbook.worksheets.iter().enumerate() {
            let Some(parsed) = self.parsed_formulas.get(sheet) else {
                continue;
            };
            let is_table = |f: i32| {
                parsed.get(f as usize).is_some_and(|(node, _)| {
                    matches!(
                        node.as_ref(),
                        Node::FunctionKind {
                            kind: Function::Table,
                            ..
                        }
                    )
                })
            };
            if !(0..parsed.len() as i32).any(is_table) {
                continue;
            }
            for (row, column, cell) in worksheet.sheet_data.cells() {
                if let Cell::ArrayFormula {
                    f,
                    r,
                    kind: ArrayKind::Cse,
                    ..
                } = &*cell
                {
                    if is_table(*f) {
                        let anchor = CellReferenceIndex {
                            sheet: sheet as u32,
                            row,
                            column,
                        };
                        anchors.push((anchor, *f, *r));
                    }
                }
            }
        }
        let mut tables = Vec::new();
        for (anchor, f, (width, height)) in anchors {
            let node = self.parsed_formulas[anchor.sheet as usize][f as usize]
                .0
                .clone();
            if let Node::FunctionKind { args, .. } = node.as_ref() {
                if let Ok(inputs) = self.data_table_inputs(args, anchor, width, height) {
                    tables.push(DataTable {
                        anchor,
                        width,
                        height,
                        inputs,
                    });
                }
            }
        }
        tables
    }

    /// Works out the data tables, after the passes. Returns whether a table
    /// changed.
    pub(crate) fn evaluate_data_tables(&mut self, tables: &[DataTable]) -> bool {
        let mut changed = false;
        for table in tables {
            changed |= self.evaluate_data_table(table);
        }
        changed
    }

    fn evaluate_data_table(&mut self, table: &DataTable) -> bool {
        let cases = self.data_table_cases(table);
        // What the passes left is kept aside, and put back as it was.
        let evaluated = std::mem::take(&mut self.evaluation.cells);
        let circular = self.evaluation.circular.clone();
        let links = self.links.clone();
        let strings = self.workbook.shared_strings.len();
        self.evaluation.what_if = Some(WhatIf::default());

        let (width, height) = table.size();
        let mut results = vec![vec![ArrayNode::Empty; width]; height];
        let iterative = self.workbook.settings.iterative_calculation.clone();
        for case in cases {
            for (input, value) in &case.values {
                self.substitute(*input, value);
            }
            // A case iterates like the workbook does, carrying on from the
            // values the cells hold.
            let mut run = |model: &mut Self| {
                model.evaluation.cells.clear();
                model.evaluation.tainted.clear();
                model.evaluation.circular = circular.clone();
                for &(formula, i, j) in &case.formulas {
                    results[i][j] = calc_result_to_array_node(model.evaluate_cell(formula));
                }
            };
            if iterative.enabled {
                self.iterate(&iterative, run);
            } else {
                run(self);
            }
        }

        let what_if = self.evaluation.what_if.take().unwrap_or_default();
        self.put_back(what_if);
        self.forget_strings_from(strings);
        self.links = links;
        self.evaluation.circular = circular;
        self.evaluation.cells = evaluated;
        // What was written and put back may have changed the used areas.
        self.evaluation.used_areas.clear();
        self.write_data_table(table, results)
    }

    /// The cases of a table, with the values read as the workbook has them.
    fn data_table_cases(&mut self, table: &DataTable) -> Vec<Case> {
        let (width, height) = table.size();
        let corner = table.at(table.anchor.row - 1, table.anchor.column - 1);
        match table.inputs {
            Inputs::Column(input) => (0..height)
                .map(|i| Case {
                    values: vec![(input, self.evaluate_cell(table.left_of(i)))],
                    formulas: (0..width).map(|j| (table.above(j), i, j)).collect(),
                })
                .collect(),
            Inputs::Row(input) => (0..width)
                .map(|j| Case {
                    values: vec![(input, self.evaluate_cell(table.above(j)))],
                    formulas: (0..height).map(|i| (table.left_of(i), i, j)).collect(),
                })
                .collect(),
            Inputs::Both { row, column } => {
                let above: Vec<CalcResult> = (0..width)
                    .map(|j| self.evaluate_cell(table.above(j)))
                    .collect();
                let left: Vec<CalcResult> = (0..height)
                    .map(|i| self.evaluate_cell(table.left_of(i)))
                    .collect();
                let mut cases = Vec::with_capacity(width * height);
                for (i, column_value) in left.iter().enumerate() {
                    for (j, row_value) in above.iter().enumerate() {
                        cases.push(Case {
                            values: vec![(row, row_value.clone()), (column, column_value.clone())],
                            formulas: vec![(corner, i, j)],
                        });
                    }
                }
                cases
            }
        }
    }

    /// Gives the input cell the value of a case, in place of what it holds.
    fn substitute(&mut self, input: CellReferenceIndex, value: &CalcResult) {
        self.put_aside(input);
        let s = self
            .fetch_cell(input)
            .map(|cell| cell.get_style())
            .unwrap_or_default();
        let cell = match value {
            CalcResult::Number(v) => Cell::NumberCell { v: *v, s },
            CalcResult::Boolean(v) => Cell::BooleanCell { v: *v, s },
            CalcResult::String(text) => Cell::SharedString {
                si: self.shared_string_index(text),
                s,
            },
            CalcResult::Error { error, .. } => Cell::ErrorCell {
                ei: error.clone(),
                s,
            },
            _ => Cell::EmptyCell { s },
        };
        // The inputs are references to cells of the sheet: this cannot fail.
        let written = self
            .workbook
            .worksheet_mut(input.sheet)
            .and_then(|worksheet| worksheet.update_cell(input.row, input.column, cell));
        debug_assert!(
            written.is_ok(),
            "an input cell could not be written: {written:?}"
        );
        // The input may be beyond what a whole column or row is clipped to.
        self.note_cells_written(input.sheet, input.row, input.column);
    }

    /// The index of `text` among the shared strings, added if it is not
    /// there (it is taken out again by `forget_strings_from`).
    fn shared_string_index(&mut self, text: &str) -> i32 {
        if let Some(index) = self.shared_strings.get(text) {
            return *index as i32;
        }
        let index = self.workbook.shared_strings.len();
        self.workbook.shared_strings.push(text.to_string());
        self.shared_strings.insert(text.to_string(), index);
        index as i32
    }

    /// Takes out the shared strings added from `length` on. No cell points to
    /// them any more: the cells that did have been put back.
    fn forget_strings_from(&mut self, length: usize) {
        for text in self.workbook.shared_strings.drain(length..) {
            self.shared_strings.remove(&text);
        }
    }

    /// Puts the cell aside, as it is now, unless it already is.
    fn put_aside(&mut self, position: CellReferenceIndex) {
        let Some(what_if) = self.evaluation.what_if.as_ref() else {
            return;
        };
        if what_if.saved.contains_key(&key(position)) {
            return;
        }
        let cell = self.fetch_cell(position).map(Cow::into_owned);
        if let Some(what_if) = self.evaluation.what_if.as_mut() {
            what_if.saved.insert(key(position), cell);
        }
    }

    /// While a data table is worked out: a formula is about to be evaluated.
    /// It is put aside, and so is the area of a CSE array, which it fills
    /// whole. A dynamic array puts aside the cells it spills into or clears
    /// as it does (`put_aside_for_what_if`).
    pub(crate) fn put_formula_aside(&mut self, position: CellReferenceIndex, cell: FormulaCell) {
        self.put_aside(position);
        let Some((false, (width, height))) = cell.array else {
            return;
        };
        for row in position.row..position.row + height {
            for column in position.column..position.column + width {
                self.put_aside(CellReferenceIndex {
                    sheet: position.sheet,
                    row,
                    column,
                });
            }
        }
    }

    /// While a data table is worked out: puts aside the cells about to be
    /// written or cleared. Does nothing otherwise.
    pub(crate) fn put_aside_for_what_if<'k>(&mut self, cells: impl Iterator<Item = &'k CellKey>) {
        if self.evaluation.what_if.is_none() {
            return;
        }
        for &(sheet, row, column) in cells {
            self.put_aside(CellReferenceIndex { sheet, row, column });
        }
    }

    /// Puts back every cell that was put aside.
    fn put_back(&mut self, what_if: WhatIf) {
        for ((sheet, row, column), cell) in what_if.saved {
            // Every cell put aside was read from the sheet: this cannot fail.
            let put = self
                .workbook
                .worksheet_mut(sheet)
                .and_then(|worksheet| match cell {
                    Some(cell) => worksheet.update_cell(row, column, cell),
                    None => worksheet.remove_cell(row, column),
                });
            debug_assert!(put.is_ok(), "a cell could not be put back: {put:?}");
        }
    }

    /// Writes the results into the table. Returns whether a value changed.
    fn write_data_table(&mut self, table: &DataTable, results: Vec<Vec<ArrayNode>>) -> bool {
        let Some(formula_cell) = self
            .fetch_cell(table.anchor)
            .as_deref()
            .and_then(FormulaCell::of)
        else {
            return false;
        };
        let before = self.data_table_values(table);
        let written =
            self.set_cells_with_result(table.anchor, formula_cell, &CalcResult::Array(results));
        debug_assert!(
            written.is_ok(),
            "a data table could not be written: {written:?}"
        );
        before != self.data_table_values(table)
    }

    fn data_table_values(&self, table: &DataTable) -> Vec<ArrayNode> {
        let (width, height) = table.size();
        (0..height)
            .flat_map(|i| (0..width).map(move |j| (i, j)))
            .map(|(i, j)| {
                let position =
                    table.at(table.anchor.row + i as i32, table.anchor.column + j as i32);
                self.stored_node(position)
            })
            .collect()
    }

    /// What a cell of a table holds, as an element of the array TABLE gives.
    /// A table that was never worked out holds nothing yet.
    fn stored_node(&self, position: CellReferenceIndex) -> ArrayNode {
        match self.fetch_cell(position).as_deref() {
            None
            | Some(Cell::ArrayFormula {
                v: FormulaValue::Unevaluated,
                ..
            }) => ArrayNode::Empty,
            Some(_) => calc_result_to_array_node(self.stored_value(position)),
        }
    }

    /// Notes that a formula read `cell`, if it is in a data table.
    pub(crate) fn note_data_table_read(&mut self, cell: CellReferenceIndex) {
        let evaluation = &mut self.evaluation;
        if !evaluation.data_table_read
            && evaluation
                .data_tables
                .iter()
                .any(|table| table.contains(cell))
        {
            evaluation.data_table_read = true;
        }
    }
}
