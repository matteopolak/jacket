#import "Basic";
C :: #import "Compiler";

#run {
    root := C.compiler_get_nodes(#code {
        Point :: struct {
            x: int;
        }
        pair :: () {
            a, b := 1, 2;
        }
    });

    assert(root.kind == .BLOCK);
    block := cast(*C.Code_Block) root;

    assert(block.block_type == .IMPERATIVE && block.belongs_to_struct == null);
    declaration := cast(*C.Code_Declaration) block.statements[0];
    point := cast(*C.Code_Struct) declaration.expression;

    assert(point.kind == .STRUCT);
    assert(point.block.block_type == .DATA_DECLARATIONS);
    assert(point.block.belongs_to_struct == point);
}

#run {
    code :: #code {
        a, b := f();
    };

    root := C.compiler_get_nodes(code);
    block := cast(*C.Code_Block) root;
    compound := cast(*C.Code_Compound_Declaration) block.statements[0];

    assert(compound.kind == .COMPOUND_DECLARATION && compound.notes.count == 0);

    checked: C.Typechecked(C.Code_Declaration);

    assert(checked.expressions.count == checked.subexpressions.count);
}

main :: () {
    print("ok\n");
}

// Cites: [@evocn/graphics, modules/ctags/module.jai:65], [@ntaulbut/npp_jai_completion, module.jai:94], [@jai-toolbox/rename, module.jai:249]
//= stdout
//| ok
//= stderr
