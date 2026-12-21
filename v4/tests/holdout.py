"""Additional checks for the rows fixture. Never give these cases to the test agent."""
from itertools import product


def expected(text):
    result = []
    pending = ""
    for char in text:
        if char == "\n":
            result.append(pending)
            pending = ""
        else:
            pending += char
    if pending:
        result.append(pending)
    return result


def verify(rows):
    total = 0
    for length in range(8):
        for chars in product("aé\r\n", repeat=length):
            text = "".join(chars)
            if rows(text) != expected(text):
                raise AssertionError(f"wrong rows for {text!r}")
            total += 1
    return total


if __name__ == "__main__":
    # Run in a fresh, isolated checkout with only the reviewed candidate on the import path.
    import sys
    from pathlib import Path
    sys.path.insert(0, str(Path.cwd()))
    from reader import rows
    print("additional inputs passed", verify(rows))
