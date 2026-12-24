// Which line of one text is which line of another, so that a breakpoint set in edited text reaches the
// line the program was built from, and a stopped line of the program is shown where its text is now.

// The line (from 0) of `to` that matches line `line` (from 0) of `from`. A line with no match gets the
// next one that has one, and a line after the last match the last line of `to`.
map_line :: (from: string, to: string, line: int) -> int {
    a := split_lines(from);
    b := split_lines(to);
    at := clamp(line, 0, a.count - 1);
    head := 0;

    while head < a.count && head < b.count && a[head] == b[head] head += 1;

    if at < head return at;

    tail := 0;

    while tail < a.count - head && tail < b.count - head && a[a.count - 1 - tail] == b[b.count - 1 - tail] tail += 1;

    if at >= a.count - tail return at + b.count - a.count;

    // What changed is between the common head and tail: match its lines by their longest common run of pairs.
    rows := a.count - head - tail;
    columns := b.count - head - tail;

    if columns <= 0 return clamp(head + columns, 0, b.count - 1);

    // Past this many cells the middle is not compared line by line: the lines keep their place in it.
    if rows > MOST_CELLS / columns return clamp(at, head, head + columns - 1);

    // lengths[i * (columns + 1) + j]: the longest common subsequence of a[head + i..] and b[head + j..].
    width := columns + 1;
    lengths := NewArray((rows + 1) * width, int,, temp);

    for < row: 0..rows - 1 {
        for < column: 0..columns - 1 {
            if a[head + row] == b[head + column] lengths[row * width + column] = lengths[(row + 1) * width + column + 1] + 1;
            else lengths[row * width + column] = max(lengths[(row + 1) * width + column], lengths[row * width + column + 1]);
        }
    }

    row := 0;
    column := 0;
    target := at - head;

    while row < rows && column < columns {
        if a[head + row] == b[head + column] {
            if row >= target return head + column;

            row += 1;
            column += 1;
        } else if lengths[(row + 1) * width + column] >= lengths[row * width + column + 1] {
            row += 1;
        } else {
            column += 1;
        }
    }

    // No match further down: the first line of the common tail, or the last line.
    return clamp(head + columns, 0, b.count - 1);
}

#scope_file

MOST_CELLS :: 4 * 1024 * 1024;

split_lines :: (text: string) -> [] string {
    lines: [..] string;

    lines.allocator = temp;
    start := 0;

    for character, index: text {
        if character != 10 continue;

        array_add(*lines, slice(text, start, index - start));
        start = index + 1;
    }

    array_add(*lines, slice(text, start, text.count - start));

    return lines;
}
