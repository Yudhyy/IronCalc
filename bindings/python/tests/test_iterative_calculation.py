import math
from pathlib import Path

import ironcalc as ic
import pytest

DEFAULT = {"enabled": False, "maximum_iterations": 100, "maximum_change": 0.001}

# Built in Excel with iterative calculation on (see the xlsx tests)
EXCEL_FILE = (
    Path(__file__).resolve().parents[3]
    / "xlsx/tests/calc_tests/FINANCIAL/iterative_calculation_issue_1466.xlsx"
)


def test_iterative_calculation_is_off_by_default(um, rm):
    assert um.get_iterative_calculation() == DEFAULT
    assert rm.get_iterative_calculation() == DEFAULT


def test_set_and_get(um, rm):
    expected = {"enabled": True, "maximum_iterations": 30, "maximum_change": 0.5}
    um.set_iterative_calculation(True, 30, 0.5)
    rm.set_iterative_calculation(True, 30, 0.5)
    assert um.get_iterative_calculation() == expected
    assert rm.get_iterative_calculation() == expected


def test_a_loop_is_circular_until_iteration_is_on(rm):
    rm.set_user_input(0, 1, 1, "=B1/2+10")
    rm.set_user_input(0, 1, 2, "=A1+5")
    rm.evaluate()
    assert rm.get_formatted_cell_value(0, 1, 1) == "#CIRC!"

    rm.set_iterative_calculation(True, 100, 1e-9)
    assert rm.get_cell_value(0, 1, 1) == pytest.approx(25.0)
    assert rm.get_cell_value(0, 1, 2) == pytest.approx(30.0)

    rm.set_iterative_calculation(False, 100, 1e-9)
    assert rm.get_formatted_cell_value(0, 1, 1) == "#CIRC!"


def test_a_loop_settles_in_the_user_model(um):
    um.set_iterative_calculation(True, 100, 1e-9)
    um.set_user_input(0, 1, 1, "1000")
    um.set_user_input(0, 1, 2, "=C1*0.05")
    um.set_user_input(0, 1, 3, "=A1+B1")
    assert um.get_cell_value(0, 1, 3) == pytest.approx(1000 / 0.95)


def test_a_loop_that_never_settles_carries_on(rm):
    # As in Excel, every evaluation carries on from the values the cells hold
    rm.set_user_input(0, 1, 1, "=A1+1")
    rm.set_iterative_calculation(True, 10, 0.001)
    assert rm.get_cell_value(0, 1, 1) == 10
    rm.evaluate()
    assert rm.get_cell_value(0, 1, 1) == 20


@pytest.mark.parametrize(
    "maximum_iterations, maximum_change",
    [
        (0, 0.001),  # at least one iteration
        (32768, 0.001),  # at most 32767, as Excel
        (-1, 0.001),
        (10, -0.1),
        (10, math.nan),
        (10, math.inf),
    ],
)
def test_invalid_settings_raise(um, rm, maximum_iterations, maximum_change):
    with pytest.raises(ic.WorkbookError):
        um.set_iterative_calculation(True, maximum_iterations, maximum_change)
    with pytest.raises(ic.WorkbookError):
        rm.set_iterative_calculation(True, maximum_iterations, maximum_change)
    assert um.get_iterative_calculation() == DEFAULT
    assert rm.get_iterative_calculation() == DEFAULT


def test_invalid_settings_are_not_recorded_for_undo(um):
    with pytest.raises(ic.WorkbookError):
        um.set_iterative_calculation(True, 0, 0.001)
    assert not um.can_undo()


def test_undo_redo(um):
    um.set_user_input(0, 1, 1, "=B1/2+10")
    um.set_user_input(0, 1, 2, "=A1+5")
    um.set_iterative_calculation(True, 100, 1e-9)
    assert um.get_cell_value(0, 1, 1) == pytest.approx(25.0)

    um.undo()
    assert um.get_iterative_calculation() == DEFAULT
    assert um.get_formatted_cell_value(0, 1, 1) == "#CIRC!"

    um.redo()
    assert um.get_iterative_calculation()["enabled"] is True
    assert um.get_cell_value(0, 1, 1) == pytest.approx(25.0)


def test_settings_survive_an_xlsx_roundtrip(um, tmp_path):
    um.set_iterative_calculation(True, 50, 0.0001)
    file = str(tmp_path / "book.xlsx")
    um.save_to_xlsx(file)

    model = ic.UserModel.from_xlsx(file)
    assert model.get_iterative_calculation() == {
        "enabled": True,
        "maximum_iterations": 50,
        "maximum_change": 0.0001,
    }


def test_an_excel_workbook_keeps_the_values_stored_in_its_loops():
    model = ic.load_from_xlsx(str(EXCEL_FILE))
    assert model.get_iterative_calculation() == {
        "enabled": True,
        "maximum_iterations": 100,
        "maximum_change": pytest.approx(0.000001),
    }
    model.evaluate()
    # Iterative!B3 and B4 are kept only by their loops
    assert model.get_cell_value(0, 3, 2) == 1000
    assert model.get_cell_value(0, 4, 2) == pytest.approx(18400000)
    # An error in a loop recovers: Excel gives 1
    assert model.get_cell_value(0, 14, 2) == 1
