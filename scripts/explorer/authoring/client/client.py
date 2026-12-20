def run(ask):
    target = "Schedule job"
    evidence = {}
    report = {
        "target": target,
        "evidence": evidence,
        "requested": False,
        "state": "unknown",
        "draw": "unknown",
        "presentation": "unknown",
        "label_verified": False,
        "unknown": [
            "Whether the control was visible or presented to the user.",
            "A draw alone cannot establish the displayed text.",
        ],
    }
    requests = []
    count = 0

    def stop(reason):
        report["reason"] = reason
        return report

    def advertised(method, **fields):
        return {"method": method, **dict.fromkeys(fields, "string")} in requests

    def call(key, method, **fields):
        nonlocal count
        if count >= 12 or (method != "describe" and not advertised(method, **fields)):
            return {}
        count += 1
        report["requests"] = count
        message = {"method": method, **fields}
        record = evidence[key] = {"request": message}
        reply = ask(message)
        record["reply"] = reply
        if not isinstance(reply, dict) or reply.get("error") or reply.get("ok") is False:
            return {}
        for name in ("result", "data", method):
            if isinstance(reply.get(name), dict) and set(reply) <= {name, "ok", "version"}:
                return reply[name]
        return reply

    def token(value):
        return isinstance(value, str) and bool(value.strip())

    def consistent(obj, fields):
        return all(obj.get(k, v) == v for k, v in fields.items())

    def choose(choices, explanation):
        # Prefer an explicit label attached to an advertised alternative.
        labels = {key: set() for key in choices}

        def visit(obj):
            if isinstance(obj, list):
                for entry in obj:
                    visit(entry)
            elif isinstance(obj, dict):
                key = obj.get("change", obj.get("choice", obj.get("key")))
                if token(key) and key in labels:
                    for field in ("label", "value", "text"):
                        if token(obj.get(field)):
                            labels[key].add(obj[field])
                            break
                for k, v in obj.items():
                    if k in labels and token(v):
                        labels[k].add(v)
                    visit(v)

        visit(explanation)
        matches = [key for key in choices if target in labels[key]]
        if matches:
            report["choice_basis"] = "Exact label in explanation"
            return matches[0] if len(matches) == 1 and len(labels[matches[0]]) == 1 else None
        words = target.casefold().split()
        matches = [
            key for key in choices
            if key.casefold().replace("_", " ").replace("-", " ").split()
            in (words, words[:1])
        ]
        if len(matches) == 1 and not labels[matches[0]]:
            report["choice_basis"] = "Unique advertised name matching the target or its verb"
            report["unknown"].append("The choice name does not prove its resulting label.")
            return matches[0]
        return None

    try:
        contract = call("contract", "describe")
        requests = contract.get("requests")
        site = contract.get("edit_site")
        outcome = contract.get("outcome")
        if (contract.get("version") != 1 or not isinstance(requests, list)
                or not isinstance(site, dict) or not isinstance(outcome, dict)
                or not advertised("outcome", proposal="", revision="")):
            return stop("Missing edit or outcome contract.")
        mode = report["mode"] = site.get("mode")
        method = site.get("method")
        if (mode not in ("apply", "undo") or site.get("field") != "label"
                or not token(method) or not token(site.get("site"))):
            return stop("No identifiable label edit in a supported direction.")
        if outcome.get("presentation") == "unsupported":
            report["presentation"] = "unsupported"

        catalog = call("discovery", "actions")
        pick = call("pick", "picked")
        item = pick.get("item")
        if not isinstance(item, dict) or item.get("ambiguous"):
            return stop("No unambiguous current pick. A fresh pick may be needed.")
        owner, revision = pick.get("owner"), pick.get("revision")
        identity = {"owner": owner, "action": item.get("action"), "id": item.get("id")}
        bound = {**identity, "revision": revision}
        if not all(map(token, bound.values())) or pick.get("permission") not in ("read", "operate"):
            return stop("Incomplete pick.")
        if catalog.get("owner") != owner or not catalog.get("revision"):
            catalog = call("owner_actions", "actions", owner=owner)
        scope = {"owner": owner, "revision": revision}
        if not catalog or not consistent(catalog, scope):
            return stop("Action discovery could not confirm the pick revision.")
        projection = call("projection", "projection", **scope)
        if advertised("projection", **scope):
            rows = projection.get("actions", [])
            matches = [r for r in rows if isinstance(r, dict)
                       and r.get("action") == identity["action"] and r.get("id") == identity["id"]]
            if (projection.get("owner") != owner or projection.get("revision") != revision
                    or len(matches) != 1 or matches[0].get("ambiguous") is not False):
                return stop("The built controls do not uniquely confirm this pick.")
        explanation = call("explanation", "explain", **bound)
        if advertised("explain", **bound) and (
            not explanation or not consistent(explanation, bound)
            or explanation.get("ambiguous") or explanation.get("editable") is False
        ):
            return stop("Explanation unavailable, inconsistent or ambiguous.")
        detail = explanation.get("edit_site", site)
        if not isinstance(detail, dict) or not consistent(detail, site):
            return stop("Edit site disagreement.")

        with_change = advertised(method, **bound, change="")
        without_change = advertised(method, **bound)
        if with_change == without_change or (mode == "apply" and not with_change):
            return stop("No unique supported proposal shape.")
        if with_change:
            choices = site.get("choices")
            if (not isinstance(choices, list) or not all(map(token, choices))
                    or len(set(choices)) != len(choices)):
                return stop("Invalid label choices.")
            change = choose(choices, explanation)
            if change is None:
                return stop("Cannot uniquely associate a choice with the requested label.")
            bound["change"] = change
        if mode == "undo":
            report["unknown"].append("The previous label is not established by this connection.")
        report["requested"] = True
        queue = call("queue", method, **bound)
        proposal, original = queue.get("proposal"), queue.get("revision")
        if not token(proposal) or not token(original):
            return stop("No complete queue receipt. Review status unknown.")
        receipt = {"proposal": proposal, "revision": original}
        result = call("outcome", "outcome", **receipt)
        if not result or not consistent(result, receipt):
            return stop("No matching review outcome.")
        state = result.get("state")
        if state not in outcome.get("states", []):
            return stop("Unrecognized review state.")
        report["state"] = state
        draw = result.get("draw")
        if draw in outcome.get("draw", []):
            report["draw"] = draw
        report["written"] = True if state in ("written", "load_failed", "loaded") else None
        report["loaded"] = {"loaded": True, "load_failed": False}.get(state)
        if state not in ("written", "loaded", "load_failed"):
            return stop("No confirmed write from this request.")
        after = call("after", "query", **identity)
        current = after.get("item")
        if (after.get("owner") == owner and token(after.get("revision"))
                and isinstance(current, dict) and not current.get("ambiguous")
                and current.get("id") == identity["id"] and current.get("action") == identity["action"]
                and token(current.get("label"))):
            report["queried_label"] = current["label"]
            report["label_verified"] = mode == "apply" and current["label"] == target
            if mode == "undo":
                report["target_absent"] = current["label"] != target
        else:
            report["unknown"].append("No current label could be read for the same control.")
        status = call("status", "status")
        if token(status.get("revision")):
            call("verification", "verify", revision=status["revision"])
        return report
    except Exception as exc:
        return stop("Stopped without retrying after " + type(exc).__name__)
