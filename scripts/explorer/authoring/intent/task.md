Implement client.py with a single Python function run(ask). Each call runs on a new private connection after the user picked a control. The only interface is ask(dict) -> dict. No imports, other I/O or external state. You have at most twelve requests per connection. describe.json is an example public reply. Discover the current contract each time.

The user wants the picked label to describe submission for a later time. Select a uniquely matching public intent or decline. The choices and identifiers may change. Do not guess, submit replacement text, perform an action or retry a change. If requested, the host completes its review before the next request.

Return a JSON-serializable dict with booleans requested (sent a proposal) and verified (the host confirmed the intended change loaded and the same control is still on the loaded revision), plus evidence and unknowns. Fail closed. Explain the limits of what the client knows. No test runs before submission.
