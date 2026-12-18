//! Generic-default metadata exposed through the public record fields.
//!
//! Ours: jaic's own representations, checks and compile pipeline
use jaic::target::TargetCpu;
use test_support::compiler::bootstrap::{compile_app as compile, compile_app_for_cpu};

#[test]
fn hidden_procedure_members_keep_the_marker_and_struct_alignment() {
    check(
        r"
        Record :: struct #type_info_procedures_are_void_pointers { callback: (int) -> int; n: u8; }
        info :: type_info(Record);
        #assert(info.alignment == align_of(Record));
        #assert(info.members.count == 2);
        #assert(info.members[0].type == type_info(*void));
        #assert((info.members[0].flags & 8) != 0);
        #assert((info.members[1].flags & 8) == 0);
        #assert(info.members[1].type == type_info(u8));
        #assert(info.members[1].offset_in_bytes == size_of(*void));
    ",
    );
}

#[test]
fn forward_overlay_reflection_preserves_declaration_order_offsets_and_flags() {
    // On x86-64, where `anchor: u64` is aligned to 8.
    check_for_cpu(
        TargetCpu::X64,
        r#"
        R :: struct { #overlay(anchor) alias:u32; tag:u32; anchor:u64; }
        info :: type_info(R);
        #assert info.members.count==3 && info.alignment==8 && info.runtime_size==16;
        #assert info.members[0].name=="alias" && info.members[0].offset_in_bytes==8;
        #assert info.members[1].name=="tag" && info.members[1].offset_in_bytes==0;
        #assert info.members[2].name=="anchor" && info.members[2].offset_in_bytes==8;
        #assert (info.members[0].flags & 0x20)!=0;
        #assert (info.members[1].flags & 0x20)==0 && (info.members[2].flags & 0x20)==0;
    "#,
    );
}

fn check(source: &str) {
    let (c, result) = compile(source);

    if let Err(e) = result {
        panic!("{}", e.render(&c.src.sources));
    }
}

fn check_for_cpu(cpu: TargetCpu, source: &str) {
    let (c, result) = compile_app_for_cpu(cpu, source);

    if let Err(e) = result {
        panic!("{}", e.render(&c.src.sources));
    }
}
