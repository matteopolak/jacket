#scope_module

// Where a macro's expression, copied token by token, needs parentheses C does not: Jai has the shifts, `&`, `^` and `|` on one
// level above `*`, and `%` below `*` and `/`.

// The parentheses to add: `opens[i]` before the token `i` and `closes[i]` after it.
GME_Grouping :: struct {
    tokens: [] GME_Token;
    natives: [] CXToken;
    enumeration: *Enum;
    limit: int;
    at: int;
    opens: [] int;
    closes: [] int;
}

// An operand from the token `first` to `last`; `level` is the Jai level of its loosest operator, 0 when it has none.
GME_Operand :: struct {
    first: int;
    last: int;
    level: int;
}

// The parentheses for the tokens from `first` to before `limit`; none when they are no expression this reads. Free `opens` and
// `closes`.
gme_grouping :: (tokens: [] GME_Token, natives: [] CXToken, first: int, limit: int, enumeration: *Enum) -> GME_Grouping {
    grouping := GME_Grouping.{ tokens = tokens, natives = natives, enumeration = enumeration };

    grouping.opens = NewArray(tokens.count, int);
    grouping.closes = NewArray(tokens.count, int);

    if !gme_group_between(*grouping, first, limit) {
        for *grouping.opens it.* = 0;
        for *grouping.closes it.* = 0;
    }

    return grouping;
}

// How tightly C's binary operator `op` binds; 0 when it is none.
gme_c_precedence :: (op: string) -> int {
    if op == "||" return 1;
    if op == "&&" return 2;
    if op == "|" return 3;
    if op == "^" return 4;
    if op == "&" return 5;
    if op == "==" || op == "!=" return 6;
    if op == "<" || op == ">" || op == "<=" || op == ">=" return 7;
    if op == "<<" || op == ">>" return 8;
    if op == "+" || op == "-" return 9;
    if op == "*" || op == "/" || op == "%" return 10;

    return 0;
}

// How tightly Jai's binary operator `op` binds; 0 when it is none.
gme_jai_precedence :: (op: string) -> int {
    if op == "||" return 1;
    if op == "&&" return 2;
    if op == "==" || op == "!=" return 3;
    if op == "<" || op == ">" || op == "<=" || op == ">=" return 4;
    if op == "+" || op == "-" return 5;
    if op == "%" return 6;
    if op == "*" || op == "/" return 7;
    if op == "<<" || op == ">>" || op == "&" || op == "|" || op == "^" return 8;

    return 0;
}

// Groups the expressions between two token indexes, which `,`, `?` and `:` separate.
gme_group_between :: (grouping: *GME_Grouping, first: int, limit: int) -> bool {
    outer := grouping.limit;

    defer grouping.limit = outer;
    grouping.limit = limit;
    grouping.at = first;

    while !gme_group_ends(grouping) {
        _, ok := gme_group_binary(grouping, 1);
        if !ok return false;
        if gme_group_ends(grouping) break;

        separator := grouping.tokens[grouping.at].text;
        if separator != "," && separator != "?" && separator != ":" return false;

        grouping.at += 1;
    }

    return true;
}

// Moves past comments; true when no token is left.
gme_group_ends :: (grouping: *GME_Grouping) -> bool {
    while grouping.at < grouping.limit && grouping.tokens[grouping.at].kind == .Comment grouping.at += 1;

    return grouping.at >= grouping.limit;
}

// Reads operands and the operators between them that bind at least as tightly as `minimum`, as C groups them.
gme_group_binary :: (grouping: *GME_Grouping, minimum: int) -> GME_Operand, bool {
    left, ok := gme_group_unary(grouping);
    if !ok return left, false;

    while !gme_group_ends(grouping) && grouping.tokens[grouping.at].kind == .Punctuation {
        op := grouping.tokens[grouping.at].text;
        precedence := gme_c_precedence(op);

        if precedence == 0 || precedence < minimum break;

        grouping.at += 1;

        right, right_ok := gme_group_binary(grouping, precedence + 1);
        if !right_ok return left, false;

        // Operators of one level group from the left in both languages.
        level := gme_jai_precedence(op);
        if left.level && left.level < level gme_group_enclose(grouping, left);
        if right.level && right.level <= level gme_group_enclose(grouping, right);

        left.last = right.last;
        left.level = level;
    }

    return left, true;
}

gme_group_enclose :: (grouping: *GME_Grouping, operand: GME_Operand) {
    grouping.opens[operand.first] += 1;
    grouping.closes[operand.last] += 1;
}

// Reads one operand with its prefix operators, casts, calls and members.
gme_group_unary :: (grouping: *GME_Grouping) -> GME_Operand, bool {
    operand: GME_Operand;
    if gme_group_ends(grouping) return operand, false;

    operand.first = grouping.at;

    while !gme_group_ends(grouping) {
        text := grouping.tokens[grouping.at].text;

        if text == "-" || text == "+" || text == "~" || text == "!" || text == "&" || text == "*" {
            grouping.at += 1;
            continue;
        }

        after := gme_skip_casts(grouping.natives, grouping.at, grouping.limit, grouping.enumeration);
        if after == grouping.at break;

        grouping.at = after;
    }

    if gme_group_ends(grouping) return operand, false;

    token := grouping.tokens[grouping.at];

    if token.text == "(" {
        if !gme_group_enclosed(grouping) return operand, false;
    } else if token.kind == .Literal {
        // String literals side by side are one string.
        while grouping.at < grouping.limit && grouping.tokens[grouping.at].kind == .Literal grouping.at += 1;
    } else if token.kind == .Identifier || token.kind == .Keyword {
        grouping.at += 1;
    } else return operand, false;

    operand.last = grouping.at - 1;

    while !gme_group_ends(grouping) {
        text := grouping.tokens[grouping.at].text;

        if text == "(" || text == "[" {
            if !gme_group_enclosed(grouping) return operand, false;
        } else if text == "." || text == "->" {
            grouping.at += 2;
            if grouping.at > grouping.limit return operand, false;
        } else break;

        operand.last = grouping.at - 1;
    }

    return operand, true;
}

// Groups what is between the parenthesis or bracket at the current token and the one that closes it, and moves past that.
gme_group_enclosed :: (grouping: *GME_Grouping) -> bool {
    open := grouping.tokens[grouping.at].text;
    close := ifx open == "(" then ")" else "]";
    depth := 0;

    for index: grouping.at..grouping.limit - 1 {
        if grouping.tokens[index].text == open depth += 1;
        if grouping.tokens[index].text == close depth -= 1;

        if depth == 0 {
            if !gme_group_between(grouping, grouping.at + 1, index) return false;

            grouping.at = index + 1;

            return true;
        }
    }

    return false;
}
