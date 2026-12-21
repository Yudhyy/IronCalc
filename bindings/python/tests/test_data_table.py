from pathlib import Path

import ironcalc as ic
import pytest

# A small profit model made in Excel with a two-input data table G3:K9: the
# profit for the prices in G2:K2 (into D2) against the volumes in F3:F9 (into
# D3). See the xlsx tests.
EXCEL_FILE = (
    Path(__file__).resolve().parents[3] / "xlsx/tests/calc_tests/data_table.xlsx"
)

TABLE_CANNOT_BE_TYPED = "That function isn't valid."

# The selection B3:D6 of Excel's Data Table dialog
SELECTION = (0, 3, 2, 6, 4)


def fill(model):
    """A1 = 5, the formulas C3 = A1*10 and D3 = A1+1, the values 1 to 3 in B4:B6"""
    for row, column, value in [
        (1, 1, "5"),
        (3, 3, "=A1*10"),
        (3, 4, "=A1+1"),
        (4, 2, "1"),
        (5, 2, "2"),
        (6, 2, "3"),
    ]:
        model.set_user_input(0, row, column, value)


def results(model):
    """The results C4:D6, row by row"""
    return [
        [model.get_formatted_cell_value(0, row, column) for column in (3, 4)]
        for row in (4, 5, 6)
    ]


COLUMN_TABLE = [["10", "2"], ["20", "3"], ["30", "4"]]
EMPTY_TABLE = [["", ""], ["", ""], ["", ""]]


def test_column_input_table_is_worked_out_by_evaluate(rm):
    fill(rm)
    rm.set_data_table(*SELECTION, column_input="A1")
    rm.evaluate()
    assert rm.get_cell_formula(0, 4, 3) == "=TABLE(,A1)"
    assert results(rm) == COLUMN_TABLE
    # The model keeps its own values
    assert rm.get_cell_value(0, 3, 3) == 50


def test_row_input_table(um):
    # TABLE(A1,): the values along the first row, the formulas down the first column
    um.set_user_input(0, 1, 1, "5")
    um.set_user_input(0, 3, 3, "1")
    um.set_user_input(0, 3, 4, "2")
    um.set_user_input(0, 4, 2, "=A1*10")
    um.set_data_table(0, 3, 2, 4, 4, row_input="$A$1")
    assert um.get_cell_content(0, 4, 3) == "=TABLE(A1,)"
    assert [um.get_cell_value(0, 4, column) for column in (3, 4)] == [10, 20]


def test_two_input_table(um):
    # The formula in the corner, A2 takes the first row, A1 the first column
    fill(um)
    um.set_user_input(0, 3, 2, "=A1*A2")
    um.set_user_input(0, 3, 3, "10")
    um.set_user_input(0, 3, 4, "20")
    um.set_data_table(*SELECTION, row_input="A2", column_input="A1")
    assert um.get_cell_content(0, 4, 3) == "=TABLE(A2,A1)"
    assert results(um) == [["10", "20"], ["20", "40"], ["30", "60"]]


def test_table_follows_the_model(um):
    fill(um)
    um.set_data_table(*SELECTION, column_input="A1")
    um.set_user_input(0, 3, 3, "=A1*100")
    assert [row[0] for row in results(um)] == ["100", "200", "300"]


def test_undo_redo(um):
    fill(um)
    um.set_data_table(*SELECTION, column_input="A1")
    assert results(um) == COLUMN_TABLE

    um.undo()
    assert um.get_cell_content(0, 4, 3) == ""
    assert results(um) == EMPTY_TABLE

    um.redo()
    assert um.get_cell_content(0, 4, 3) == "=TABLE(,A1)"
    assert results(um) == COLUMN_TABLE


@pytest.mark.parametrize(
    "row_input, column_input",
    [
        (None, None),  # at least one input
        (None, "A1:A2"),  # one cell
        (None, "Sheet1!A1"),  # of the sheet of the table, without its name
        ("A", None),
        ("", None),
        (None, "XFE1"),
        (None, "C4"),  # not in the results
        ("D6", None),
    ],
)
def test_invalid_inputs_raise(um, rm, row_input, column_input):
    for model in (um, rm):
        fill(model)
        with pytest.raises(ic.WorkbookError):
            model.set_data_table(*SELECTION, row_input, column_input)
    rm.evaluate()
    assert results(um) == EMPTY_TABLE
    assert results(rm) == EMPTY_TABLE


def test_a_selection_needs_a_first_row_and_a_first_column(um):
    with pytest.raises(ic.WorkbookError):
        um.set_data_table(0, 3, 2, 3, 4, column_input="A1")  # one row
    with pytest.raises(ic.WorkbookError):
        um.set_data_table(0, 3, 2, 6, 2, column_input="A1")  # one column
    with pytest.raises(ic.WorkbookError):
        um.set_data_table(0, 1048575, 2, 1048577, 4, column_input="A1")  # past the last row


def test_nothing_refused_is_recorded_for_undo(um):
    with pytest.raises(ic.WorkbookError):
        um.set_data_table(*SELECTION, column_input="C4")
    assert not um.can_undo()


@pytest.mark.parametrize("formula", ["=TABLE(,A1)", "=table(A1,)", "=1+TABLE(A1,A2)"])
def test_table_cannot_be_typed(um, rm, formula):
    for model in (um, rm):
        with pytest.raises(ic.WorkbookError, match=TABLE_CANNOT_BE_TYPED):
            model.set_user_input(0, 4, 3, formula)
        with pytest.raises(ic.WorkbookError, match=TABLE_CANNOT_BE_TYPED):
            model.set_user_array_formula(0, 4, 3, 2, 3, formula)
        assert model.get_cell_content(0, 4, 3) == ""
    assert not um.can_undo()


def test_an_excel_table_follows_changes():
    model = ic.load_from_xlsx(str(EXCEL_FILE))
    assert model.get_cell_formula(0, 3, 7) == "=TABLE(D2,D3)"

    def profit(volume, price, overheads=20000):
        return volume * (price - 17.5) - overheads

    # G3 is the first price, 40, and the first volume, 700
    model.evaluate()
    assert model.get_cell_value(0, 3, 7) == profit(700, 40)
    assert model.get_cell_value(0, 9, 11) == profit(1300, 60)

    # Prices from 42: the whole table moves
    model.set_user_input(0, 2, 7, "42")
    model.set_user_input(0, 8, 4, "21000")  # G&A
    model.evaluate()
    assert model.get_cell_value(0, 3, 7) == profit(700, 42, 21000)
    assert model.get_cell_value(0, 9, 11) == profit(1300, 62, 21000)
    # and the model keeps its own price and volume
    assert model.get_cell_value(0, 2, 4) == 50
    assert model.get_cell_value(0, 3, 4) == 1000


def test_a_table_survives_an_xlsx_roundtrip(um, tmp_path):
    fill(um)
    um.set_data_table(*SELECTION, column_input="A1")
    file = str(tmp_path / "table.xlsx")
    um.save_to_xlsx(file)

    model = ic.UserModel.from_xlsx(file)
    assert model.get_cell_content(0, 4, 3) == "=TABLE(,A1)"
    assert results(model) == COLUMN_TABLE
    model.set_user_input(0, 3, 3, "=A1*2")
    assert [row[0] for row in results(model)] == ["2", "4", "6"]
