def run(ask):
    evidence = {}
    unknowns = [
        "The public intent does not reveal the exact label text or prove submission behavior.",
        "Control identity does not establish visibility. A draw does not prove presentation.",
    ]
    result = dict(requested=False, verified=False, evidence=evidence, unknowns=unknowns)
    stage = "Discover the public label offer"
    try:
        contract = ask({"method": "describe"})
        offer = contract["edit_site"]
        site = offer["site"]
        if (contract["version"] != 1 or contract["inspection_enabled"] is not True
                or contract["action_permission"] not in ("read", "operate")
                or offer["field"] != "label" or offer["mode"] != "apply"
                or offer["method"] != "propose_site" or not isinstance(site, str)
                or not site.strip() or "loaded" not in contract["outcome"]["states"]):
            unknowns.append("No supported, verifiable label edit was offered.")
            return result

        stage = "Find one matching public intent"
        choices, intents = offer["choices"], offer["intents"]
        goal = "Describe submission for a later time"
        if (not isinstance(choices, list) or not isinstance(intents, dict)
                or not all(isinstance(c, str) and c.strip() for c in choices)
                or len(set(choices)) != len(choices) or set(choices) != set(intents)
                or not all(isinstance(v, str) and v.strip() for v in intents.values())):
            unknowns.append("The choices and intent descriptions are incomplete or inconsistent.")
            return result
        matches = [c for c in choices if intents[c].strip().casefold() == goal.casefold()]
        if len(matches) != 1:
            unknowns.append("No unique public intent matches the requested wording.")
            return result
        change = matches[0]
        expected = dict(site=site, change=change, intent=intents[change])
        evidence["offer"] = expected

        stage = "Check public request shapes"
        for method, fields in (("actions", ()), ("picked", ()),
                               ("propose_site", ("owner", "action", "id", "revision", "change")),
                               ("outcome", ("proposal", "revision")),
                               ("query", ("owner", "action", "id"))):
            if {"method": method, **dict.fromkeys(fields, "string")} not in contract["requests"]:
                unknowns.append("Missing public request for " + method)
                return result

        stage = "Identify the current pick"
        catalog = ask({"method": "actions"})
        pick = ask({"method": "picked"})
        owner, original, item = pick["owner"], pick["revision"], pick["item"]
        target = dict(owner=owner, action=item["action"], id=item["id"])
        if (not all(isinstance(v, str) and v.strip() for v in (*target.values(), original))
                or catalog.get("error") or pick.get("error") or item.get("ambiguous")
                or pick["permission"] not in ("read", "operate")
                or catalog.get("owner", owner) != owner
                or catalog.get("revision", original) != original):
            unknowns.append("The pick is ambiguous, stale or inconsistent with discovery.")
            return result
        evidence["picked"] = dict(target, revision=original)

        stage = "Obtain a proposal receipt for the picked revision"
        result["requested"] = True
        receipt = ask(dict(target, method="propose_site", revision=original, change=change))
        proposal = receipt["proposal"]
        if (receipt.get("error") or receipt.get("queued") is False
                or not isinstance(proposal, str) or not proposal.strip()
                or receipt["revision"] != original):
            unknowns.append("No matching queue receipt.")
            return result
        evidence["proposal"] = proposal

        stage = "Confirm the reviewed change loaded"
        outcome = ask(dict(method="outcome", proposal=proposal, revision=original))
        evidence["state"] = outcome.get("state")
        evidence["draw"] = outcome.get("draw", "unknown")
        if (outcome.get("error") or outcome["state"] != "loaded"
                or outcome.get("proposal", proposal) != proposal
                or outcome.get("original_revision", original) != original):
            unknowns.append("No confirmed load for this proposal.")
            return result
        confirmation = outcome.get("confirmation", outcome)
        loaded = outcome.get("loaded_revision", confirmation.get("loaded_revision"))
        if (not isinstance(loaded, str) or not loaded.strip()
                or outcome.get("revision", original) != original
                or any(confirmation[k] != v for k, v in expected.items())):
            unknowns.append("The load does not confirm the offered site, change and intent on a known revision.")
            return result
        evidence["confirmed"] = dict(expected, loaded_revision=loaded)

        stage = "Find the same control on the loaded revision"
        current = ask(dict(target, method="query"))
        control = current["item"]
        observed = dict(owner=current["owner"], action=control["action"], id=control["id"])
        evidence["current"] = dict(observed, revision=current["revision"])
        if (current.get("error") or control.get("ambiguous")
                or observed != target or current["revision"] != loaded):
            unknowns.append("The same control could not be confirmed on the loaded revision.")
            return result
        result["verified"] = True
    except Exception:
        unknowns.append("Request failed or reply was incomplete at step: " + stage)
    return result
