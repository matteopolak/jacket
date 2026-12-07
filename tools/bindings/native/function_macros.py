"""Procedures for the function-like macros of C headers, written from the macro's own body.

Bindings_Generator binds object-like macros as constants; a macro with parameters has no symbol and no type, so
`MACROS` below gives each one the types of its parameters and result and the body is translated from the header.

    declarations(MACROS['freetype'], read_header)   # the text to append to the module's generated declarations

Docs: docs/tools/native-bindings.md.
"""

import re

# Module name -> (pin of the headers, macros). A macro is (name, header, [(parameter, type)], result type): the header
# is relative to its pin's folder and the types are Jai types. The result of a macro that is a statement list is None.
MACROS = {
    'freetype': ('freetype', [
        ('FT_HAS_KERNING', 'include/freetype/freetype.h', [('face', 'FT_Face')], 'bool'),
        ('FT_HAS_COLOR', 'include/freetype/freetype.h', [('face', 'FT_Face')], 'bool'),
    ]),
    'SDL': ('sdl2-runtime-headers', [
        ('SDL_BUTTON', 'include/SDL2/SDL_mouse.h', [('x', 's32')], 'u32'),
        ('SDL_VERSION', 'include/SDL2/SDL_version.h', [('x', '*SDL_version')], None),
        ('SDL_LoadBMP', 'include/SDL2/SDL_surface.h', [('file', '*u8')], '*SDL_Surface'),
    ]),
    'X11': ('x11', [
        ('ScreenOfDisplay', 'include/X11/Xlib.h', [('dpy', '*Display'), ('scr', 's32')], '*Screen'),
        ('DefaultScreen', 'include/X11/Xlib.h', [('dpy', '*Display')], 's32'),
        ('DefaultScreenOfDisplay', 'include/X11/Xlib.h', [('dpy', '*Display')], '*Screen'),
        ('DefaultRootWindow', 'include/X11/Xlib.h', [('dpy', '*Display')], 'Window'),
        ('DefaultGC', 'include/X11/Xlib.h', [('dpy', '*Display'), ('scr', 's32')], 'GC'),
        ('DefaultVisual', 'include/X11/Xlib.h', [('dpy', '*Display'), ('scr', 's32')], '*Visual'),
        ('BlackPixel', 'include/X11/Xlib.h', [('dpy', '*Display'), ('scr', 's32')], 'u64'),
        ('WhitePixel', 'include/X11/Xlib.h', [('dpy', '*Display'), ('scr', 's32')], 'u64'),
        ('XDestroyImage', 'include/X11/Xutil.h', [('ximage', '*XImage')], 's32'),
    ]),
}

# Modules whose headers define `static inline` functions, as {module: (pin, folder of the headers, the specifier the
# headers write them with)}: each one is written as an `inline` procedure, its types and body read from the header.
STATIC_INLINE = {
    'Metal': ('sdk', 'System/Library/Frameworks/Metal.framework/Headers', 'MTL_INLINE'),
}

# Object-like macros that are another name for a C type, as {module: [(name, header)]}: written `name :: <that type>;`.
TYPE_ALIASES = {
    'X11': [('Bool', 'include/X11/Xlib.h'), ('Status', 'include/X11/Xlib.h')],
}

# Object-like macros that are a compound literal, `#define RED CLITERAL(Color){ 230, 41, 55, 255 }`, as
# {module: (pin, headers)}: written `RED :: Color.{ 230, 41, 55, 255 };`.
RECORD_CONSTANTS = {
    'Raylib': ('raylib', ['src/raylib.h']),
}

RECORD_CONSTANT = re.compile(r'^#define[ \t]+(\w+)[ \t]+(?:CLITERAL\((\w+)\)|\((\w+)\))\{([^}]*)\}', re.M)

C_TYPES = {'int': 's32', 'unsigned': 'u32', 'long': 's64', 'char': 'u8', 'short': 's16', 'void': 'void'}

TOKEN = re.compile(r'''\s*(?:(?P<num>0[xX][0-9a-fA-F]+[uUlL]*|\d+[uUlL]*)|(?P<id>[A-Za-z_]\w*)|(?P<str>"(?:\\.|[^"\\])*")'''
                   r'''|(?P<op>->|<<|>>|<=|>=|==|!=|&&|\|\||[-+*/%&|^~!<>=(),.\[\]{};]))''')

BINARY = {'||': 1, '&&': 2, '|': 3, '^': 4, '&': 5, '==': 6, '!=': 6, '<': 7, '>': 7, '<=': 7, '>=': 7,
          '<<': 8, '>>': 8, '+': 9, '-': 9, '*': 10, '/': 10, '%': 10}


def tokens(text):
    out, at = [], 0
    text = text.rstrip()
    while at < len(text):
        found = TOKEN.match(text, at)
        if not found:
            raise ValueError(f'cannot read C macro text at {text[at:at + 20]!r}')
        at = found.end()
        kind = found.lastgroup
        value = found.group(kind)
        if kind == 'num':
            value = re.sub(r'[uUlL]+$', '', value)
        out.append((kind, value))
    return out


class Parser:
    """A C expression of a macro body, as nested tuples: ('bin', op, a, b), ('un', op, a), ('cast', type, a),
    ('call', f, [args]), ('member', a, name), ('index', a, i), ('id', name), ('num', text) and ('str', text)."""

    def __init__(self, text, parameters):
        self.tokens = tokens(text)
        self.at = 0
        self.parameters = parameters

    def peek(self, ahead=0):
        index = self.at + ahead
        return self.tokens[index] if index < len(self.tokens) else (None, None)

    def take(self):
        token = self.peek()
        self.at += 1
        return token

    def expect(self, value):
        if self.take()[1] != value:
            raise ValueError(f'expected {value!r} in a C macro body')

    def done(self):
        return self.at >= len(self.tokens)

    def expression(self, floor=0):
        left = self.unary()
        while True:
            kind, value = self.peek()
            if kind != 'op' or value not in BINARY or BINARY[value] <= floor:
                return left
            self.take()
            left = ('bin', value, left, self.expression(BINARY[value]))

    def unary(self):
        kind, value = self.peek()
        if kind == 'op' and value in ('!', '~', '-', '&', '*', '+'):
            self.take()
            return ('un', value, self.unary())
        if kind == 'op' and value == '(' and self.is_cast():
            self.take()
            names = []
            while self.peek()[1] != ')':
                names.append(self.take()[1])
            self.take()
            return ('cast', ' '.join(names), self.unary())
        return self.postfix(self.primary())

    def is_cast(self):
        """`(type)` before an operand: names that are not parameters, then `)` and something an operand starts with."""
        ahead = 1
        names = []
        while self.peek(ahead)[0] == 'id':
            names.append(self.peek(ahead)[1])
            ahead += 1
        if not names or self.peek(ahead)[1] != ')' or any(name in self.parameters for name in names):
            return False
        kind, value = self.peek(ahead + 1)
        return kind in ('id', 'num', 'str') or value in ('(', '~', '!', '-', '&', '*')

    def primary(self):
        kind, value = self.take()
        if kind in ('num', 'str', 'id'):
            return ({'num': 'num', 'str': 'str', 'id': 'id'}[kind], value)
        if value == '(':
            inner = self.expression()
            self.expect(')')
            return inner
        if value == '{':
            items = []
            while self.peek()[1] != '}':
                items.append(self.expression())
                if self.peek()[1] == ',':
                    self.take()
            self.take()
            return ('init', items)
        raise ValueError(f'unexpected {value!r} in a C macro body')

    def postfix(self, base):
        while True:
            kind, value = self.peek()
            if value == '->' or value == '.':
                self.take()
                base = ('member', base, self.take()[1])
            elif value == '[':
                self.take()
                index = self.expression()
                self.expect(']')
                base = ('index', base, index)
            elif value == '(':
                self.take()
                args = []
                while self.peek()[1] != ')':
                    args.append(self.expression())
                    if self.peek()[1] == ',':
                        self.take()
                self.take()
                base = ('call', base, args)
            else:
                return base


def jai_type(c_type):
    """A C type written in a cast, as the Jai type: the C names of the fundamental types, any other as it is."""
    names = c_type.split()
    if names and names[0] == 'unsigned' and len(names) > 1:
        return {'long': 'u64', 'int': 'u32', 'short': 'u16', 'char': 'u8'}.get(names[-1], 'u32')
    return C_TYPES.get(c_type, c_type)


def jai(node, nested=False):
    """The Jai expression for `node`. `nested` is true inside an operator, where a binary expression gets parentheses."""
    kind = node[0]
    if kind in ('num', 'id'):
        return node[1]
    if kind == 'str':
        return node[1]
    if kind == 'init':
        return '.{ ' + ', '.join(jai(item) for item in node[1]) + ' }'
    if kind == 'member':
        return f'{jai(node[1], True)}.{node[2]}'
    if kind == 'index':
        return f'{jai(node[1], True)}[{jai(node[2])}]'
    if kind == 'call':
        callee = node[1]
        if callee[0] == 'un' and callee[1] == '*':
            callee = callee[2]  # calling through a function pointer is calling the pointer
        return f'{jai(callee, True)}({", ".join(jai(arg) for arg in node[2])})'
    if kind == 'cast':
        text = f'cast({jai_type(node[1])}) {jai(node[2], True)}'
        return f'({text})' if nested else text
    if kind == 'un':
        op, operand = node[1], node[2]
        if op == '!':
            if operand[0] == 'un' and operand[1] == '!':
                text = f'{jai(operand[2], True)} != 0'
                return f'({text})' if nested else text
            text = f'{jai(operand, True)} == 0'
            return f'({text})' if nested else text
        if op == '&':
            return '*' + jai(operand, True)
        if op == '*':
            return jai(operand, True) + '.*'
        return op + jai(operand, True)
    text = f'{jai(node[2], True)} {node[1]} {jai(node[3], True)}'
    return f'({text})' if nested else text


def macro_text(header, name):
    """(parameters, body) of the function-like macro `name` in the text of a header."""
    found = re.search(r'^[ \t]*#[ \t]*define[ \t]+' + re.escape(name) + r'\(([^)]*)\)((?:\\\n|[^\n])*)', header, re.M)
    if not found:
        raise ValueError(f'no function-like macro {name} in the header')
    body = found.group(2).replace('\\\n', ' ')
    body = re.sub(r'/\*.*?\*/', ' ', body, flags=re.S)
    return [p.strip() for p in found.group(1).split(',') if p.strip()], body.strip()


def procedure(header, name, parameters, result):
    """The procedure for the macro `name`: its parameters are the table's, renamed from the header's."""
    c_parameters, body = macro_text(header, name)
    if len(c_parameters) != len(parameters):
        raise ValueError(f'{name} takes {len(c_parameters)} parameters in the header, the table gives {len(parameters)}')
    renames = {c: jai_name for c, (jai_name, _) in zip(c_parameters, parameters)}
    signature = ', '.join(f'{jai_name}: {kind}' for jai_name, kind in parameters)
    if body.startswith('{'):
        statements = [s.strip() for s in body.strip('{} \t').split(';') if s.strip()]
        lines = []
        for statement in statements:
            parser = Parser(statement, set(c_parameters))
            target = parser.expression()
            if parser.take()[1] != '=':
                raise ValueError(f'{name}: a statement of the body is not an assignment')
            value = parser.expression()
            lines.append(f'    {jai(rename(target, renames))} = {jai(rename(value, renames))};')
        text = f'{name} :: inline ({signature}) {{\n' + '\n'.join(lines) + '\n}\n'
    else:
        parser = Parser(body, set(c_parameters))
        tree = rename(parser.expression(), renames)
        if not parser.done():
            raise ValueError(f'{name}: the body is more than one expression')
        value = jai(tree)
        if result and result[0] in 'us' and result[1:].isdigit() and tree[0] == 'bin':
            value = f'cast({result}) ({value})'
        text = f'{name} :: inline ({signature}) -> {result} {{\n    return {value};\n}}\n'
    return f'// The C macro `{name}({", ".join(c_parameters)})`, as a procedure.\n' + text


def rename(node, names):
    """`node` with the macro's parameter names replaced by the table's."""
    if node[0] == 'id':
        return ('id', names.get(node[1], node[1]))
    if node[0] in ('num', 'str'):
        return node
    if node[0] == 'init':
        return ('init', [rename(item, names) for item in node[1]])
    if node[0] == 'call':
        return ('call', rename(node[1], names), [rename(arg, names) for arg in node[2]])
    if node[0] == 'bin':
        return ('bin', node[1], rename(node[2], names), rename(node[3], names))
    if node[0] == 'un':
        return ('un', node[1], rename(node[2], names))
    if node[0] == 'cast':
        return ('cast', node[1], rename(node[2], names))
    if node[0] == 'member':
        return ('member', rename(node[1], names), node[2])
    return ('index', rename(node[1], names), rename(node[2], names))


def alias(header, name):
    """`name :: <type>;` for `#define name <C type>`."""
    found = re.search(r'^[ \t]*#[ \t]*define[ \t]+' + re.escape(name) + r'[ \t]+([A-Za-z_][\w ]*?)[ \t]*$', header, re.M)
    if not found:
        raise ValueError(f'no `#define {name} <type>` in the header')
    return f'// The C macro `{name}`, another name for `{found.group(1)}`.\n{name} :: {jai_type(found.group(1))};\n'


FUNDAMENTAL = {'double': 'float64', 'float': 'float32', 'uint8_t': 'u8', 'uint16_t': 'u16', 'uint32_t': 'u32',
               'uint64_t': 'u64', 'int8_t': 's8', 'int16_t': 's16', 'int32_t': 's32', 'int64_t': 's64', 'int': 's32',
               'unsigned int': 'u32', 'unsigned': 'u32', 'long': 's64', 'unsigned long': 'u64', 'short': 's16',
               'unsigned short': 'u16', 'char': 'u8', 'unsigned char': 'u8', 'BOOL': 'bool', 'bool': 'bool',
               'size_t': 'u64'}


def c_type(text):
    """The Jai type of a C type as a function writes it: `double`, `NSUInteger`, `const char *`."""
    text = re.sub(r'\bconst\b|\bstruct\b|\b__unsafe_unretained\b', ' ', text)
    pointers = text.count('*')
    name = ' '.join(text.replace('*', ' ').split())
    return '*' * pointers + FUNDAMENTAL.get(name, name)


def split_top(text, separator):
    """`text` split at `separator`, outside any braces and parentheses."""
    parts, depth, start = [], 0, 0
    for at, char in enumerate(text):
        if char in '{(':
            depth += 1
        elif char in '})':
            depth -= 1
        elif char == separator and depth == 0:
            parts.append(text[start:at])
            start = at + 1
    parts.append(text[start:])
    return [part.strip() for part in parts if part.strip()]


def statement(text, parameters):
    """One statement of a function body as Jai: a declaration, an assignment or a return."""
    names = set(parameters)
    if text.startswith('return'):
        return f'return {jai(Parser(text[len("return"):], names).expression())};'
    declaration = re.match(r'^((?:const\s+)?[A-Za-z_][\w\s\*]*?[\s\*])([A-Za-z_]\w*)\s*(?:=\s*(.*))?$', text, re.S)
    if declaration and not re.match(r'^[A-Za-z_][\w.\[\]>-]*\s*=', text):
        kind, name, initial = declaration.group(1), declaration.group(2), declaration.group(3)
        names.add(name)
        value = f' = {jai(Parser(initial, names).expression())}' if initial else ''
        return f'{name}: {c_type(kind)}{value};'
    parser = Parser(text, names)
    target = parser.expression()
    if parser.take()[1] != '=':
        raise ValueError(f'a statement is not a declaration, an assignment or a return: {text}')
    return f'{jai(target)} = {jai(parser.expression())};'


def static_inline(header, specifier):
    """The `inline` procedures for the functions `header` writes with `specifier`."""
    parts = []
    pattern = r'^' + re.escape(specifier) + r'[ \t]+([^\n(]*?)[ \t]*\b(\w+)[ \t]*\(([^)]*)\)[^{;]*\{'
    for found in re.finditer(pattern, header, re.M):
        depth, at = 1, found.end()
        while depth and at < len(header):
            depth += {'{': 1, '}': -1}.get(header[at], 0)
            at += 1
        body = re.sub(r'//[^\n]*|/\*.*?\*/', ' ', header[found.end():at - 1], flags=re.S)
        parameters = []
        for parameter in split_top(found.group(3), ','):
            kind, name = re.match(r'^(.*?)(\w+)$', parameter, re.S).groups()
            parameters.append((name, c_type(kind)))
        lines = [statement(text, [n for n, _ in parameters]) for text in split_top(body, ';')]
        signature = ', '.join(f'{name}: {kind}' for name, kind in parameters)
        parts.append(f'// The C function `{found.group(2)}`, which the header defines.\n'
                     f'{found.group(2)} :: inline ({signature}) -> {c_type(found.group(1))} {{\n'
                     + ''.join(f'    {line}\n' for line in lines) + '}\n')
    return parts


def record_constants(text):
    """The constants for the compound-literal macros of the header text `text`.

    >>> record_constants('#define RED CLITERAL(Color){ 230, 41, 55, 255 }   // Red')
    ['RED :: Color.{ 230, 41, 55, 255 };']
    """
    return [f'{name} :: {first or second}.{{ {", ".join(part.strip() for part in body.split(","))} }};'
            for name, first, second, body in RECORD_CONSTANT.findall(text)]


def declarations(module, read, headers=lambda pin, folder: []):
    """The text to append to the module's declarations: `read(pin, header)` is the text of a header of a pin."""
    pin, macros = MACROS.get(module, (None, []))
    parts = []
    if module in RECORD_CONSTANTS:
        record_pin, record_headers = RECORD_CONSTANTS[module]
        for header in record_headers:
            parts += record_constants(read(record_pin, header))
    for name, header in TYPE_ALIASES.get(module, []):
        parts.append(alias(read(pin or module.lower(), header), name))
    for name, header, parameters, result in macros:
        parts.append(procedure(read(pin, header), name, parameters, result))
    if module in STATIC_INLINE:
        inline_pin, folder, specifier = STATIC_INLINE[module]
        for header in headers(inline_pin, folder):
            parts += static_inline(read(inline_pin, header), specifier)
    return '\n'.join(parts)
