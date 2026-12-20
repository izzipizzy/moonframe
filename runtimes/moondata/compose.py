"""Compile bounded, typed local projections and many-to-one joins."""

import math
import operator
import time
from graphlib import CycleError, TopologicalSorter

from .store import Batch, digest

OPERATIONS = {
    # keep-sorted start
    "add": operator.add,
    "divide": operator.truediv,
    "multiply": operator.mul,
    "subtract": operator.sub,
    # keep-sorted end
}


def dependencies(spec):
    if spec["kind"] != "derived":
        return []
    return [spec["from"]] + ([spec["join"]["source"]] if "join" in spec else [])


def plan(sources, requested):
    """The catalog is already topologically sorted. Visit each input once."""
    needed = set(requested)
    for name in reversed(sources):
        if name in needed:
            needed.update(dependencies(sources[name]))
    return [name for name in sources if name in needed]


def expression(value):
    if isinstance(value, str):
        return None, [value]
    if isinstance(value, dict) and len(value) == 1:
        op, refs = next(iter(value.items()))
        if op in OPERATIONS and isinstance(refs, list) and len(refs) == 2 and all(isinstance(r, str) for r in refs):
            return op, refs
    raise ValueError("Expected a field reference or a binary arithmetic expression")


def compile_catalog(sources):
    graph = {}
    for name, spec in sources.items():
        if spec["kind"] == "derived":
            if not isinstance(spec.get("from"), str):
                raise ValueError(f"{name} needs a source")
            if "join" in spec:
                join = spec["join"]
                if not isinstance(join, dict) or not isinstance(join.get("source"), str):
                    raise ValueError(f"Invalid join in {name}")
                if join.get("how", "required") not in ("required", "inner", "left"):
                    raise ValueError(f"Invalid join mode in {name}")
                if spec["from"] == join["source"]:
                    raise ValueError(f"Self join in {name}")
        graph[name] = dependencies(spec)
        for parent in graph[name]:
            if parent not in sources:
                raise ValueError(f"{name} needs unknown source {parent}")
    try:
        ordered = list(TopologicalSorter(graph).static_order())
    except CycleError as error:
        raise ValueError("Dependency cycle: " + " → ".join(error.args[1])) from None
    for name in ordered:
        spec = sources[name]
        parents = graph[name]
        if not parents:
            continue
        if "join" in spec:
            on = spec["join"].get("on")
            if not isinstance(on, dict) or not on:
                raise ValueError(f"{name} needs join keys")
            left, right = (sources[p]["fields"] for p in parents)
            for a, b in on.items():
                if not isinstance(b, str) or a not in left or left[a] != right.get(b):
                    raise ValueError(f"Incompatible join keys in {name}")
        select = spec.get("select")
        if not isinstance(select, dict) or not select:
            raise ValueError(f"{name} needs a projection")
        fields = {}
        for column, value in select.items():
            op, refs = expression(value)
            for ref in refs:
                source, _, field = ref.partition(".")
                if source not in parents or field not in sources[source]["fields"]:
                    raise ValueError(f"Unknown input {ref} in {name}")
                kind = sources[source]["fields"][field]
                if op and kind != "number":
                    raise ValueError(f"{name}.{column} requires numeric inputs")
                fields[column] = kind
        spec["fields"] = fields
        # An input can restart at revision 1 after its definition changes.
        # Invalidate dependent snapshots even when the new number is identical.
        spec["input_definitions"] = {p: digest(sources[p]) for p in parents}
    return {name: sources[name] for name in ordered}


def join_key(row, columns):
    values = tuple(row.get(column) for column in columns)
    return None if None in values else values


def evaluate(spec, inputs):
    """Return rows and the zero-based input positions for each output row."""
    left = spec["from"]
    join = spec.get("join")
    lookup = {}
    if join:
        right = join["source"]
        for i, row in enumerate(inputs[right]):
            key = join_key(row, join["on"].values())
            if key is None:
                continue
            if key in lookup:
                raise ValueError(f"Duplicate join key in {right} at row {i + 1}")
            lookup[key] = i
    projections = {col: expression(value) for col, value in spec["select"].items()}
    rows, links = [], []
    for i, row in enumerate(inputs[left]):
        positions = [i]
        context = {left: row}
        if join:
            match = lookup.get(join_key(row, join["on"]))
            if match is None:
                how = join.get("how", "required")
                if how == "required":
                    raise ValueError(f"No {right} match for {left} row {i + 1}")
                if how == "inner":
                    continue
            positions.append(match)
            context[right] = {} if match is None else inputs[right][match]
        output = {}
        for column, (op, refs) in projections.items():
            values = []
            for ref in refs:
                source, _, field = ref.partition(".")
                values.append(context[source].get(field))
            if None in values:
                continue
            if op:
                try:
                    value = OPERATIONS[op](*values)
                except ZeroDivisionError:
                    raise ValueError(f"Division by zero in {column} at row {i + 1}") from None
                if not math.isfinite(value):
                    raise ValueError(f"Nonfinite result in {column}")
                output[column] = value
            else:
                output[column] = values[0]
        rows.append(output)
        links.append(positions)
    return rows, links


def describe(spec):
    if "join" not in spec:
        return "Projection"
    join = spec["join"]
    keys = ", ".join(f"{spec['from']}.{a} = {join['source']}.{b}" for a, b in join["on"].items())
    return f"{join.get('how', 'required').capitalize()} join on {keys}"


def materialize(store, specs, states, active, pending):
    """Evaluate reachable nodes once in topological order, under one transaction."""
    waiting = set(pending)
    for name in active:
        spec = specs[name]
        parents = dependencies(spec)
        if not parents:
            continue
        state = states[name]
        failed = next((p for p in parents if states[p].get("error")), None)
        if failed:
            # Surface current input health without replacing the last good output.
            state["error"] = f"{failed}: {states[failed]['error']}"
            continue
        if waiting.intersection(parents) or any("order" not in states[p] for p in parents):
            waiting.add(name)
            continue
        versions = {p: states[p]["revision"] for p in parents}
        if state.get("inputs") == versions or state.get("failed_inputs") == versions:
            continue
        inputs = {p: list(store.records(p, states[p]).values()) for p in parents}
        try:
            rows, links = evaluate(spec, inputs)
            now = time.time()
            store.replace_rows(name, spec, state, Batch(rows=rows), now)
        except ValueError as error:
            state.update(error=str(error), failed_inputs=versions)
            store.save(name, state)
            continue
        state.pop("failed_inputs", None)
        state.pop("error", None)
        state.update(mode="derived", checked=now, inputs=versions, links=links)
        store.save(name, state)
    return waiting


def trace(store, specs, states, name, row, revision):
    """Walk only the requested row. Positions are relative to a validated revision."""
    if (type(row) is not int or row < 1 or revision != states[name].get("revision")
            or row > len(states[name].get("order", []))):
        return {"error": "This row changed. Select it again."}
    steps = []
    visited = set()

    def visit(source, index):
        if (source, index) in visited:
            return
        if len(steps) >= 16:
            raise ValueError("This trace exceeds 16 input rows")
        visited.add((source, index))
        state, spec = states[source], specs[source]
        if state.get("error"):
            raise ValueError(f"{source} is stale. Refresh before tracing.")
        key = state["order"][index]
        record = store.record(source, key)
        step = {"source": source, "row": index + 1, "revision": state["revision"],
                "values": record, "kind": spec["kind"]}
        steps.append(step)
        parents = dependencies(spec)
        if parents:
            step["operation"] = describe(spec)
            step["formulas"] = {}
            for column, value in spec["select"].items():
                op, refs = expression(value)
                step["formulas"][column] = f"{op}({', '.join(refs)})" if op else refs[0]
            for parent, position in zip(parents, state["links"][index]):
                if state["inputs"][parent] != states[parent].get("revision"):
                    raise ValueError("Inputs changed. Refresh before tracing.")
                if position is not None:
                    visit(parent, position)
                else:
                    step["unmatched"] = parent

    try:
        visit(name, row - 1)
    except ValueError as error:
        return {"error": str(error)}
    return {"steps": steps}
