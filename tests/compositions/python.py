"""Exercise composed annotations through actual generated Python APIs."""
import sys
from array import array
from pathlib import Path
from collections.abc import Callable
from typing import cast

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "target/compositions"))
from bindings import RenamedListView, ProjectionSetView, WrappedScalarsView, CachedChildrenView, OptionalRootView, CachedRootView, CachedChoiceKind
from intrlay import Some, Storage, zeroed, FloatView
from bindings import ZeroedArraysInput, ZeroedArraysView
from bindings import NumericItemsView, ReusableBatchInput, ReusableBatchView, ReusableRowInput, SharedView
from bindings import ContainersView, TupleRootView, TupleTreeView
from bindings import NumericOwnersInput, NumericOwnersView

numeric_owner_bytes = Path("target/compositions/numeric-owners.bin").read_bytes()
numeric_owner_input: NumericOwnersInput = dict(
    boxed=[11, 12], vector=[21, 22], rc=[31, 32], arc=[41, 42], optional=[51, 52],
    empty=[], absent=None, nested=[[61, 62], []], fixed_slices=[[71, 72], []],
    fixed=[81, 82], matrix=[[1., 2.], [3., 4.]], tuple=("tuple", [91, 92], 93),
    flattened=(101, [102, 103]), optional_items=[111, None], structural=[121, 122],
    rc_text="rc", arc_text="arc", rc_vector=[131, 132],
)
assert bytes(NumericOwnersView.create(numeric_owner_input).storage.bytes) == numeric_owner_bytes
numeric_owner_backing = bytearray([0xa5]) * (len(numeric_owner_bytes) + 32)
owners = NumericOwnersView.create_in_place(memoryview(numeric_owner_backing)[16:], numeric_owner_input)
for owner_name, first in [("boxed", 11), ("vector", 21), ("rc", 31), ("arc", 41)]:
    values = getattr(owners, owner_name)
    assert isinstance(values, memoryview) and values.format == "I"
    assert values is not getattr(owners, owner_name) and values[0] == first
    offset = getattr(owners, owner_name + "_byte_offset")
    assert getattr(owners, owner_name + "_byte_length") == values.nbytes
    values[0] += 1
    assert owners.storage.u32[offset // 4] == first + 1
assert len(owners.empty) == 0 and owners.empty_byte_length == 0
assert owners.optional is not None and owners.optional[1] == 52 and owners.absent is None
assert owners.nested[0][1] == 62 and len(owners.nested[1]) == 0
assert owners.fixed_slices[0][1] == 72 and owners.fixed[1] == 82
assert len(owners.matrix) == 2 and list(owners.matrix[1]) == [3, 4]
assert owners.tuple.field_0 == "tuple" and owners.tuple.field_1[1] == 92
assert owners.flattened_field_1_1 == 103
assert owners.optional_items[0] == 111 and owners.optional_items[1] is None
assert owners.structural[1] == 122
assert owners.rc_text == "rc" and owners.arc_text == "arc" and owners.rc_vector[1] == 132
assert all(value == 0xa5 for value in numeric_owner_backing[:16])
assert all(value == 0xa5 for value in numeric_owner_backing[16 + len(numeric_owner_bytes):])

containers = ContainersView.create(dict(
    label="containers 🦀", items=[(11, "first"), (22, "second")], pair=(7, 91),
    nested=((53,), ("nested", True)), wide=(1, 2, 3, 4, 5, 6, 7, 8, 9),
    first=42, second=42, samples=array("I", [3, 5, 8]), note="shared"))
assert bytes(containers.storage.bytes) == Path("target/compositions/containers.bin").read_bytes()
assert containers.items[1].field_1 == "second"
assert containers.nested.field_0.field_0 == 53
assert containers.wide.field_8 == 9
containers.pair.field_0 = 8
assert containers.pair.field_0 == 8
assert TupleRootView.create((17, "root")).field_1 == "root"
tuple_tree = TupleTreeView.create(dict(value=(1,), children=([dict(value=(2,), children=([],))],)))
assert tuple_tree.children.field_0[0].value.field_0 == 2

zero_input: ZeroedArraysInput = dict(id=73, points=zeroed(3), flags=zeroed(4), matrix=zeroed(),
                                    present=zeroed(), nested=[zeroed(2), zeroed(0)], empty=zeroed())
zero_expected = Path('target/compositions/zeroed.bin').read_bytes()
zero_owner = bytearray([0xa5] * (len(zero_expected) + 32))
zero_view = ZeroedArraysView.create_in_place(memoryview(zero_owner)[16:], zero_input)
assert bytes(zero_view.storage.bytes) == zero_expected
assert bytes(ZeroedArraysView.create(zero_input).storage.bytes) == zero_expected
assert zero_owner[:16] == bytes([0xa5] * 16)
assert zero_owner[16 + len(zero_expected):] == bytes([0xa5] * 16)
for index in range(4):
    zero_view.matrix[index] = 7
zero_view.set_matrix(zeroed())
assert bytes(zero_view.storage.bytes) == zero_expected
from value_enums import SparseState, SparseStateView, StateAlias, StateAliasView, ValueChoiceAliasInput, ValueChoiceAliasKind, ValueChoiceAliasView, ValueChoiceKind, ValueEnumsInput, ValueEnumsView
from value_enums import ProjectedEnumsInput, ProjectedEnumsView, ProjectedMode
from value_enums import NestedEnumValuesInput, NestedEnumValuesView, PaddedState
import value_enums

enum_input: ValueEnumsInput = {
    "choice": {
        "kind": ValueChoiceKind.Present, "state": SparseState.Last, "optional": SparseState.Middle,
        "fixed": [SparseState.First, SparseState.Last],
        "states": [SparseState.Middle, SparseState.First], "text": "hello",
    },
}
enum_view = ValueEnumsView.create(enum_input)
enum_alias: ValueChoiceAliasInput = {"kind": ValueChoiceAliasKind.Empty}
assert ValueChoiceAliasView.create(enum_alias).tag == 9 and enum_view.choice.tag == 91
if enum_input["choice"]["kind"] == ValueChoiceKind.Present:
    assert enum_input["choice"]["state"] == SparseState.Last
assert bytes(enum_view.storage.bytes) == (Path(__file__).resolve().parents[2] / "target/compositions/value-enums.bin").read_bytes()
assert enum_view.choice.present_state is not None
assert enum_view.choice.present_state == 0xffffffff
assert enum_view.choice.present_optional is not None and enum_view.choice.present_optional.value is not None
assert enum_view.choice.present_optional.value == 37
assert enum_view.choice.present_fixed is not None and enum_view.choice.present_states is not None
assert enum_view.choice.present_fixed[1] == 0xffffffff
assert enum_view.choice.present_states[1] == 3
enum_state = SparseStateView.create(SparseState.Last)
enum_state.replace(SparseState.Middle)
assert enum_state.tag == 37 and StateAliasView.create(StateAlias.First).tag == 3
invalid_enums: list[Callable[[], object]] = [
    lambda: SparseStateView.create(cast(SparseState, 0)),
    lambda: ValueChoiceAliasView.create(cast(ValueChoiceAliasInput, {"kind": 0})),
]
for invalid_enum in invalid_enums:
    try:
        invalid_enum()
    except ValueError:
        pass
    else:
        raise AssertionError("unknown enum tag was accepted")

def padded(value: float) -> FloatView:
    return memoryview(array("f", [value, 0, 0, 0]))

projected_input: ProjectedEnumsInput = {
    "states": memoryview(array("I", [SparseState.Middle, SparseState.First, SparseState.Last])),
    "fixed": memoryview(array("I", [SparseState.First, SparseState.Last])),
    "empty": memoryview(array("I")), "current": memoryview(array("I", [SparseState.Last])),
    "mode": memoryview(array("I", [ProjectedMode.Idle])),
    "modes": [memoryview(array("I", [ProjectedMode.Idle])), memoryview(array("I", [ProjectedMode.Active]))],
}
projected_expected = Path("target/compositions/projected-enums.bin").read_bytes()
projected_owner = bytearray([0xa5] * (len(projected_expected) + 32))
projected = ProjectedEnumsView.create_in_place(memoryview(projected_owner)[16:], projected_input)
assert bytes(projected.storage.bytes) == projected_expected
for region in [projected.states, projected.fixed, projected.empty, projected.current, projected.mode, projected.modes[1]]:
    assert isinstance(region, memoryview) and region.itemsize == 4 and region.obj is projected_owner
assert list(projected.states) == [37, 3, 0xffffffff] and list(projected.fixed) == [3, 0xffffffff]
assert len(projected.empty) == 0 and projected.current[0] == 0xffffffff
assert projected.mode is not None and projected.mode[0] == 3 and projected.modes[1][0] == 255
projected.states[1] = SparseState.Last
projected.fixed[0] = SparseState.Middle
projected.current[0] = SparseState.First
projected.mode[0] = ProjectedMode.Active
projected.modes[1][0] = ProjectedMode.Idle
assert bytes(projected.storage.bytes) == Path("target/compositions/projected-enums-updated.bin").read_bytes()
assert projected_owner[:16] == bytes([0xa5] * 16)
assert projected_owner[16 + len(projected_expected):] == bytes([0xa5] * 16)
projected_reopened = ProjectedEnumsView(projected.storage.bytes)
assert projected_reopened.states[1] == 0xffffffff and projected_reopened.mode is not None
assert projected_reopened.mode[0] == 255

nested_input: NestedEnumValuesInput = {
    "state": PaddedState.Last, "optional": PaddedState.Middle, "boxed": PaddedState.First,
    "fixed": [PaddedState.First, PaddedState.Last],
    "states": [PaddedState.Middle, PaddedState.First],
    "indexed": [{"state": PaddedState.Middle, "optional": PaddedState.First}],
    "projected": memoryview(array("I", [PaddedState.First, 0, 0, 0, PaddedState.Last, 0, 0, 0])),
    "write_only": PaddedState.First, "read_only": PaddedState.Middle,
}
nested = NestedEnumValuesView.create(nested_input)
assert bytes(nested.storage.bytes) == Path("target/compositions/nested-enums.bin").read_bytes()
assert nested.state is PaddedState.Last and nested.optional is PaddedState.Middle
assert nested.boxed is PaddedState.First and nested.fixed[1] is PaddedState.Last
assert nested.states[0] is PaddedState.Middle
assert nested.indexed.get_state(0) is PaddedState.Middle and nested.indexed.get_optional(0) is PaddedState.First
assert not hasattr(value_enums, "PaddedStateView") and not hasattr(nested, "write_only")
assert vars(NestedEnumValuesView)["read_only"].fset is None
assert list(nested.projected) == [3, 0, 0, 0, 0xffffffff, 0, 0, 0]
nested.state = PaddedState.First
nested.optional = None
assert nested.optional is None
nested.optional = PaddedState.Last
nested.set_boxed(PaddedState.Middle)
nested.fixed[1] = PaddedState.Middle
nested.states[0] = PaddedState.Last
nested.indexed.set_state(0, PaddedState.Last)
nested.indexed.set_optional(0, None)
assert nested.indexed.get_optional(0) is None
nested.indexed.set_optional(0, PaddedState.Middle)
nested.set_write_only(PaddedState.Last)
nested.projected[4] = PaddedState.Middle
nested_reopened = NestedEnumValuesView(nested.storage.bytes)
assert nested_reopened.state is PaddedState.First and nested_reopened.optional is PaddedState.Last
assert nested_reopened.boxed is PaddedState.Middle and nested_reopened.fixed[1] is PaddedState.Middle
assert nested_reopened.states[0] is PaddedState.Last and nested_reopened.indexed.get_state(0) is PaddedState.Last
assert nested_reopened.indexed.get_optional(0) is PaddedState.Middle
assert nested_reopened.read_only is PaddedState.Middle and nested_reopened.projected[4] == PaddedState.Middle

numeric = NumericItemsView.create({'items': [{'id': 7, 'position': [1., 2., 3.], 'matrix': [[4., 5.], [6., 7.]], 'padded': padded(8.), 'weights': memoryview(array('f', [9., 10.])), 'wide': [11, 12], 'read_only': [13., 14.], 'write_only': [15, 16]}]})
owner = bytearray(16) + numeric.storage.bytes
items = NumericItemsView(memoryview(owner)[16:]).items
assert items.get_position_component(0, 2) == 3
assert items.get_matrix_component(0, 3) == 7
assert items.get_padded_component(0, 3) == 0
assert items.get_weights_component(0, 1) == 10
items.set_position_component(0, 1, 22.)
items.set_weights_component(0, 0, 29.)
items.set_wide_component(0, 1, 0xffffffffffffffff)
items.set_write_only_component(0, 0, -123)
assert items[0].position[1] == 22 and items[0].weights[0] == 29
assert items[0].wide[1] == 0xffffffffffffffff and items[0].write_only[0] == -123
items[0].position[2] = 33
assert items.get_position_component(0, 2) == 33
assert not hasattr(items, 'set_read_only_component') and not hasattr(items, 'get_write_only_component')

renamed = RenamedListView.create({"items": [{"first": 11, "second": 22}]})
assert renamed.items.get_first(0) == 11
renamed.items.set_second(0, 23)
assert renamed.items[0].second == 23

projection = ProjectionSetView.create({"direct": padded(1), "optional": padded(2), "boxed": padded(3), "elements": [padded(4), padded(5)], "read_only": padded(6)})
for value in [projection.direct, projection.optional, projection.boxed, projection.elements[0], projection.read_only]:
    assert isinstance(value, memoryview) and len(value) == 4
assert projection.direct is not projection.direct
assert projection.optional is not projection.optional
assert projection.boxed is not projection.boxed
assert projection.optional is not None
projection.optional[0] = 7
assert projection.optional[0] == 7
assert projection.read_only is not None and not projection.read_only.readonly

wrapped = WrappedScalarsView.create({"present": 1, "absent": None, "boxed": 2, "nested": Some(3), "missing_inner": Some(None), "items": [4, None], "fixed": [5, None], "read_only": 6, "write_only": 7})
length = len(wrapped.storage.bytes)
wrapped.present = 11
wrapped.absent = 12
wrapped.set_boxed(13)
wrapped.set_nested(14)
wrapped.set_missing_inner(15)
wrapped.items[0] = 16
wrapped.items[1] = 17
wrapped.fixed[0] = 18
wrapped.fixed[1] = 19
wrapped.set_write_only(20)
assert (wrapped.present, wrapped.absent, wrapped.boxed) == (11, 12, 13)
assert wrapped.nested is not None and wrapped.nested.value == 14
assert wrapped.missing_inner is not None and wrapped.missing_inner.value == 15
assert list(wrapped.items) == [16, None] and list(wrapped.fixed) == [18, 19]
assert len(wrapped.storage.bytes) == length
assert not hasattr(wrapped, "set_read_only") and not hasattr(wrapped, "write_only")

root_items: list[Some[int | None] | None] = [None, Some(None), Some(2)]
for item in root_items:
    root = OptionalRootView.create(item)
    root.set(9)
    assert root.value is None if item is None else root.value is not None and root.value.value == 9

cached = CachedChildrenView.create({"child": {"value": 1}, "absent": None, "boxed": {"value": 2}, "nested": Some({"value": 3}), "choice": {"kind": CachedChoiceKind.Value, "child": {"value": 4}}})
assert cached.child is not cached.child and cached.child is not None
assert cached.absent is None and cached.boxed is not cached.boxed
assert cached.nested is not cached.nested and cached.nested is not None and cached.nested.value is not None
assert cached.choice.value_child is not cached.choice.value_child and cached.choice.value_child is not None
assert cached.choice.value_child.value is not None
cached.child.value = 21
cached.nested.value.value = 22
cached.choice.value_child.value.value = 23
assert cached.child.value == 21 and cached.nested.value.value == 22
assert cached.choice.value_child.value.value == 23
before = bytes(cached.storage.bytes)
try:
    setattr(cached.nested, "value", None)
except AttributeError:
    pass
else:
    raise AssertionError("Some payload reference must be read-only")
fresh = CachedChildrenView(cached.storage.bytes)
assert fresh.nested is not None and fresh.nested.value is not None
assert cached.nested.value.value == fresh.nested.value.value == 22
assert bytes(cached.storage.bytes) == before
print("Python composition regressions passed")
cached_root = CachedRootView.create({"value": 1})
assert cached_root.value is not cached_root.value and cached_root.value is not None
cached_root.value.value = 2
assert cached_root.value.value == 2


def check_reuse() -> None:
    pair = Storage(bytearray(8))
    pair.u32[0], pair.u32[1] = 18, 42
    root = SharedView.wrap(pair)
    assert root.storage is pair and root.value == 18
    assert SharedView.wrap(pair, root, 4) is root and root.value == 42

    first_row: ReusableRowInput = dict(values=[10, 20], child=dict(value=1))
    last_row: ReusableRowInput = dict(values=[30], child=dict(value=2))
    value: ReusableBatchInput = dict(rows=[first_row, last_row], row=first_row)
    batch = ReusableBatchView.create(value)
    destination = bytearray([0xcc]) * (len(batch.storage.bytes) + 8)
    end = ReusableBatchView.write_into(destination, value)
    assert end == len(batch.storage.bytes) and destination[:end] == batch.storage.bytes
    assert destination[end:] == b"\xcc" * 8
    assert ReusableBatchView.create_in_place(destination, value).storage.bytes == batch.storage.bytes
    assert SharedView.write_into(destination, dict(value=42)) == SharedView.BYTE_SIZE
    assert SharedView(destination).value == 42
    for invalid in (memoryview(destination)[1:], memoryview(destination)[:end - 1]):
        try:
            ReusableBatchView.write_into(invalid, value)
        except ValueError:
            pass
        else:
            raise AssertionError("write_into accepted an invalid buffer")
    rows = batch.get_rows_into()
    item = batch.get_row_into()
    assert batch.get_row_into() is not item
    old_child = item.child
    old_values = item.values
    assert item.values is not old_values
    assert rows.get_into(1, item) is item
    assert list(item.values) == [30] and item.child is not None and item.child.value == 2
    assert old_child is not None and old_child.value == 1 and list(old_values) == [10, 20]
    assert batch.row.child is not None and batch.row.child.value == 1
    other_batch = ReusableBatchView.create(dict(rows=[dict(values=[], child=None)], row=last_row))
    assert ReusableBatchView.wrap(other_batch.storage, batch) is batch
    assert batch.row.child is not None and batch.row.child.value == 2 and len(rows) == 2
    assert batch.get_rows_into(rows) is rows
    assert len(rows) == 1
    assert rows.get_into(0, item) is item
    assert item.child is None and len(item.values) == 0
    try:
        rows.get_into(-1, item)
    except IndexError:
        pass
    else:
        raise AssertionError("get_into accepted a negative index")


check_reuse()
