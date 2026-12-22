"""Pick whole, related blocks of one source file within a byte budget. No model or parser."""
import io
import re

BUDGET = 16000
NAME = r"[A-Za-z_][\w-]*"
KEYWORDS = "async|class|const|def|default|enum|export|fn|func|function|impl|interface|let|pub|struct|type|var"
STARTS = re.compile(rf"(?:{KEYWORDS})\s|@|{NAME}\s*\(\)\s*\{{")
DEFINES = re.compile(rf"(?:(?:{KEYWORDS})(?:\([^)]*\))?\s+)*({NAME})\s*(?:\(|=|:|<|\{{|$)")
CLOSES = re.compile(r"[\])}]|(?:fi|done|esac|end|else|then|do|EOF)\b")
COMMENTS = ("#", "//", "/*", " *", "*/")


def split(source):
    # Rust's str::lines splits only at LF (including CRLF). Preserve the
    # original terminators for exact replacements and excerpt limits.
    return list(io.StringIO(source, newline="\n"))


def blocks(lines):
    """Start a block at an unindented definition, with the comments directly above it."""
    starts = {0}
    for i in range(1, len(lines)):
        line, above = lines[i], lines[i - 1]
        if not line.strip() or line[0] in " \t" or CLOSES.match(line):
            continue
        comment = line.startswith(COMMENTS)
        if (comment and not above.strip()
                or STARTS.match(line) and not above.startswith((*COMMENTS, "@"))):
            starts.add(i)
    edges = sorted(starts)
    return list(zip(edges, [*edges[1:], len(lines)]))


def choose(lines, line, budget=BUDGET, hints=""):
    """Return merged [start, end) ranges. The block at the cited line has priority."""
    def size(a, b):
        return sum(len(text.encode()) for text in lines[a:b])

    def defined(a, b):
        return {m[1] for text in lines[a:b] if text[0] not in " \t#" and (m := DEFINES.match(text))}

    if not 1 <= line <= len(lines):
        raise ValueError("source line no longer exists")
    at = line - 1
    if size(at, line) > budget // 2:
        raise ValueError("the cited line is too long to review")
    if size(0, len(lines)) <= budget:
        return [(0, len(lines))]
    every = blocks(lines)
    home = next((a, b) for a, b in every if a <= at < b)
    first, last = home
    core = budget * 7 // 10
    if size(first, last) > core:
        first, last, used = at, line, size(at, line)
        grow = True
        while grow:
            grow = False
            for i in (first - 1, last):
                if home[0] <= i < home[1] and used + len(lines[i].encode()) <= core:
                    used += len(lines[i].encode())
                    first, last, grow = min(first, i), max(last, i + 1), True
    picked = [(first, last)]
    used = size(first, last)
    # Name the function even when only the middle of it fits.
    for i in range(home[0], min(home[0] + 3, first)):
        if used + size(i, i + 1) > budget:
            break
        picked.append((i, i + 1))
        used += size(i, i + 1)

    def words(text):
        return set(re.findall(NAME, text))

    near = words("".join(lines[max(first, at - 12):at + 13]))
    wide, tests, own = words("".join(lines[first:last])), words(hints), defined(*home)
    ranked = []
    for a, b in every:
        if (a, b) != home:
            names = defined(a, b)
            score = (4 * len(names & near) + 2 * len(names & wide) + 2 * len(names & tests)
                     + len(own & words("".join(lines[a:b]))))
            if score:
                ranked.append((-score, size(a, b), a, b))
    for _, length, a, b in sorted(ranked):
        if used + length <= budget:
            picked.append((a, b))
            used += length
    # Spend the rest beside the cited block. A caller often sits next to it.
    for i, step in ((first - 1, -1), (last, 1)):
        for _ in range(25):
            if (not 0 <= i < len(lines) or any(a <= i < b for a, b in picked)
                    or used + len(lines[i].encode()) > budget):
                break
            picked.append((i, i + 1))
            used += len(lines[i].encode())
            i += step
    merged = []
    for a, b in sorted(picked):
        if merged and a <= merged[-1][1]:
            merged[-1] = (merged[-1][0], max(b, merged[-1][1]))
        else:
            merged.append((a, b))
    return merged


def excerpts(source, line, *, radius=None, hints=""):
    """An explicit radius is a hard privacy limit. Otherwise pick related blocks."""
    lines = split(source)
    if not 1 <= line <= len(lines):
        raise ValueError("source line no longer exists")
    ranges = (choose(lines, line, hints=hints) if radius is None
              else [(max(0, line - 1 - radius), min(len(lines), line + radius))])
    return [(a + 1, "".join(lines[a:b])) for a, b in ranges]
