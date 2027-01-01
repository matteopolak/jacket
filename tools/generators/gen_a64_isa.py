#!/usr/bin/env python3
"""Generate the arm64 encodings `jaic-isa` uses from Arm's machine-readable architecture data (AARCHMRS, pinned in
tools/test-data.toml).

For every encoding of each allowed mnemonic: the bits that are fixed, the bits its operands go in and the features it
needs. The data is Arm's, under the BSD 3-clause license whose text the output carries (docs/third-party.md). What an
instruction does and how its operands are written are not in the data; they are hand-written beside the output.
"""
import argparse
import json
import re
import sys
import tarfile
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from generators.jai_codegen import write_or_check
from toolkit import test_data
from toolkit.repo import ROOT

OUTPUTS = ["crates/jaic-isa/src/a64/codes.rs"]
DOWNLOADS = True

# The mnemonics taken from each group of the A64 instruction set.
WANTED = {
    "dpimm/addsub_imm": "ADD ADDS SUB SUBS",
    "dpimm/log_imm": "AND ORR EOR ANDS",
    "dpimm/movewide": "MOVN MOVZ MOVK",
    "dpimm/bitfield": "SBFM BFM UBFM",
    "dpimm/extract": "EXTR",
    "dpreg/dp_2src": "UDIV SDIV LSLV LSRV ASRV RORV CRC32B CRC32H CRC32W CRC32X CRC32CB CRC32CH CRC32CW CRC32CX",
    "dpreg/dp_1src": "RBIT REV16 REV32 REV CLZ CLS",
    "dpreg/log_shift": "AND BIC ORR ORN EOR EON ANDS BICS",
    "dpreg/addsub_shift": "ADD ADDS SUB SUBS",
    "dpreg/addsub_ext": "ADD ADDS SUB SUBS",
    "dpreg/addsub_carry": "ADC ADCS SBC SBCS",
    "dpreg/condcmp_reg": "CCMN CCMP",
    "dpreg/condcmp_imm": "CCMN CCMP",
    "dpreg/condsel": "CSEL CSINC CSINV CSNEG",
    "dpreg/dp_3src": "MADD MSUB SMADDL SMSUBL SMULH UMADDL UMSUBL UMULH",
    "simd_dp/floatdp1": "FMOV FABS FNEG FSQRT FCVT FRINTN FRINTP FRINTM FRINTZ FRINTA FRINTX FRINTI",
    "simd_dp/floatdp2": "FMUL FDIV FADD FSUB FMAX FMIN",
    "simd_dp/floatdp3": "FMADD",
    "simd_dp/floatcmp": "FCMP",
    "simd_dp/floatsel": "FCSEL",
    "simd_dp/float2int": "FCVTZS FCVTZU SCVTF UCVTF FMOV",
    "control/condbranch": "B",
    "control/exception": "BRK",
    "control/systemmove": "MRS",
    "control/branch_reg": "BR BLR RET",
    "control/branch_imm": "B BL",
    "control/compbranch": "CBZ CBNZ",
    "control/testbranch": "TBZ TBNZ",
    "control/hints": "NOP YIELD",
    "control/barriers": "DSB DMB ISB",
    "ldst/ldst_pos": "STRB LDRB LDRSB STR LDR STRH LDRH LDRSH LDRSW PRFM",
    "ldst/ldst_unscaled": "STURB LDURB LDURSB STUR LDUR STURH LDURH LDURSH LDURSW",
    "ldst/ldst_regoff": "STRB LDRB LDRSB STR LDR STRH LDRH LDRSH LDRSW",
    "ldst/ldstpair_off": "STP LDP LDPSW",
    "ldst/ldst_immpre": "STRB LDRB LDRSB STR LDR STRH LDRH LDRSH LDRSW",
    "ldst/ldst_immpost": "STRB LDRB LDRSB STR LDR STRH LDRH LDRSH LDRSW",
    "ldst/ldstpair_pre": "STP LDP",
    "ldst/ldstpair_post": "STP LDP",
    "dpimm/pcreladdr": "ADR ADRP",
    "ldst/ldstord": "STLRB LDARB STLRH LDARH STLR LDAR",
    "ldst/ldstexclr": "STXRB STLXRB LDXRB LDAXRB",
    "ldst/comswap": "CASB CASLB CASAB CASALB CASH CASLH CASAH CASALH CAS CASL CASA CASAL",
    "ldst/memop": " ".join(
        f"{op}{order}{size}" for op in ("LDADD", "LDCLR", "LDEOR", "LDSET", "SWP") for order in ("", "A", "L", "AL")
        for size in ("", "B", "H")),
    "simd_dp/asimdsame": "SHADD SQADD SRHADD SQSUB CMGT CMGE SSHL SRSHL SMAX SMIN SABD ADD CMTST MLA MUL SMAXP SMINP "
                         "ADDP FMAXNM FMLA FADD FCMEQ FMAX AND BIC FMINNM FMLS FSUB FMIN ORR ORN UHADD UQADD URHADD "
                         "UQSUB CMHI CMHS USHL URSHL UMAX UMIN UABD SUB CMEQ FMAXNMP FADDP FMUL FCMGE FMAXP FDIV "
                         "EOR BSL FMINNMP FABD BIT BIF FCMGT FMINP UMAXP UMINP",
    "simd_dp/asimdmisc": "REV64 REV16 REV32 CLS CNT CLZ SQABS CMGT CMEQ CMLT ABS XTN SQXTN FRINTN FRINTM SCVTF FABS "
                         "FRINTP FRINTZ FCVTZS SQNEG CMGE CMLE NEG SQXTUN UQXTN FRINTA UCVTF FNEG FCVTZU FSQRT NOT RBIT",
    "simd_dp/asimdshf": "SSHR SSRA SHL SHRN SSHLL USHR USRA SRI SLI USHLL",
    "simd_dp/asimdperm": "UZP1 TRN1 ZIP1 UZP2 TRN2 ZIP2",
    "simd_dp/asimdext": "EXT",
    "simd_dp/asimdtbl": "TBL TBX",
    "simd_dp/asimdins": "DUP SMOV UMOV INS",
    "simd_dp/asimdimm": "MOVI MVNI",
    "simd_dp/asimdall": "SADDLV SMAXV SMINV ADDV UADDLV UMAXV UMINV",
    "simd_dp/asimddiff": "SADDL SADDW SSUBL SMLAL SMLSL SMULL PMULL UADDL UADDW USUBL UMLAL UMLSL UMULL",
    "simd_dp/cryptoaes": "AESE AESD AESMC AESIMC",
    "simd_dp/cryptosha3": "SHA1C SHA1P SHA1M SHA1SU0 SHA256H SHA256H2 SHA256SU1",
    "simd_dp/cryptosha2": "SHA1H SHA1SU1 SHA256SU0",
    "simd_dp/cryptosha512_3": "SHA512H SHA512H2 SHA512SU1 RAX1",
    "simd_dp/cryptosha512_2": "SHA512SU0",
    "simd_dp/crypto4": "EOR3 BCAX",
    "simd_dp/crypto3_imm6": "XAR",
}

# Forms of an allowed mnemonic that are not taken: a byte access with an extended (not shifted) index, and the
# barrier only a later extension has.
UNUSED = set(
    "DSB_BON_BARRIERS STRB_32B_LDST_REGOFF LDRB_32B_LDST_REGOFF LDRSB_64B_LDST_REGOFF LDRSB_32B_LDST_REGOFF "
    "STR_B_LDST_REGOFF LDR_B_LDST_REGOFF MOVI_ASIMDIMM_M_SM MVNI_ASIMDIMM_M_SM MOVI_ASIMDIMM_D_DS "
    "MOVI_ASIMDIMM_D2_D "
    # A pair of float registers is not moved with the base updated.
    "STP_S_LDSTPAIR_PRE LDP_S_LDSTPAIR_PRE STP_D_LDSTPAIR_PRE LDP_D_LDSTPAIR_PRE STP_Q_LDSTPAIR_PRE LDP_Q_LDSTPAIR_PRE "
    "STP_S_LDSTPAIR_POST LDP_S_LDSTPAIR_POST STP_D_LDSTPAIR_POST LDP_D_LDSTPAIR_POST STP_Q_LDSTPAIR_POST LDP_Q_LDSTPAIR_POST".split())

# `cbz` and `cbnz` of an `x` register are the `w` ones with bit 31 set.
UNUSED |= {"CBZ_64_COMPBRANCH", "CBNZ_64_COMPBRANCH"}

# The float groups also hold the half-precision forms, the compares with zero and the conversions within the vector
# registers; only `S` and `D` with a general register are used.
UNUSED_FLOAT = re.compile(r"_(H|HS|HD|SH|DH|SZ|DZ|HZ)_FLOAT|_[SD]Z_FLOAT|_(H32|32H|H64|64H|SISD|64VX|V64I)")

HEADER = """\
// Generated by tools/generators/gen_a64_isa.py from AARCHMRS {version}. Do not edit.
//
// The encodings come from Arm's machine-readable architecture data, which carries this notice:
//
{notice}
// Fields: the fixed bits, the bits operands go in, and the features needed (`FEAT_` omitted).
"""

NOTICE = """\
Copyright (c) 2010-2026 Arm Limited or its affiliates. All rights reserved.
This document is Non-Confidential and licensed under the BSD 3-clause license.

Redistribution and use in source and binary forms, with or without modification, are permitted provided that the
following conditions are met:
1. Redistributions of source code must retain the above copyright notice, this list of conditions and the following
   disclaimer.
2. Redistributions in binary form must reproduce the above copyright notice, this list of conditions and the following
   disclaimer in the documentation and/or other materials provided with the distribution.
3. Neither the name of the copyright holder nor the names of its contributors may be used to endorse or promote
   products derived from this software without specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS" AND ANY EXPRESS OR IMPLIED WARRANTIES,
INCLUDING, BUT NOT LIMITED TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL,
SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR
SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY OF LIABILITY,
WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
"""


def literal(value):
    return f"0x{value >> 16:04x}_{value & 0xffff:04x}"


def features(condition, found):
    """The `FEAT_` names a condition mentions."""
    if isinstance(condition, dict):
        if condition.get("_type") == "AST.Identifier" and condition.get("value", "").startswith("FEAT_"):
            found.add(condition["value"][len("FEAT_"):])
        for value in condition.values():
            features(value, found)
    elif isinstance(condition, list):
        for value in condition:
            features(value, found)


def encodings(node, path, inherited, found):
    """Every instruction below `node`, as (group path, name, fixed bits, operand bits, features)."""
    needs = set(inherited)
    features(node.get("condition"), needs)
    if node.get("_type") == "Instruction.Instruction":
        bits, operands = 0, 0
        for field in node["encoding"]["values"]:
            start, width = field["range"]["start"], field["range"]["width"]
            for i, bit in enumerate(reversed(field["value"]["value"].strip("'"))):
                assert i < width
                if bit == "1":
                    bits |= 1 << (start + i)
                elif bit == "x":
                    operands |= 1 << (start + i)
        found.append(("/".join(path), node["name"], bits, operands, sorted(needs)))
        return
    for child in node.get("children", []):
        below = path if node.get("name") == "A64" else path + [node["name"]]
        encodings(child, below, needs, found)


def generate(data):
    instructions = next(i for i in data["instructions"] if i["name"] == "A64")
    found = []
    encodings(instructions, [], set(), found)
    meta = data["_meta"]
    release = meta["version"]["ref"]
    notice = "".join(f"// {line}".rstrip() + "\n" for line in NOTICE.splitlines())
    out = [HEADER.format(version=release, notice=notice), "\nsuper::declare! {\n"]
    for group, mnemonics in WANTED.items():
        wanted = set(mnemonics.split())
        taken = set()
        for where, name, bits, operands, needs in found:
            mnemonic = name.split("_")[0]
            floating = group.startswith("simd_dp/float") and UNUSED_FLOAT.search(name.upper())
            if where == group and mnemonic in wanted and name.upper() not in UNUSED and not floating:
                taken.add(mnemonic)
                out.append(f'    {name.upper()} = {literal(bits)}, {literal(operands)}, "{" ".join(needs)}";\n')
        # `memop` lists every combination; some sizes have no such spelling.
        missing = wanted - taken
        if missing and group != "ldst/memop":
            raise SystemExit(f"{group} has no {' '.join(sorted(missing))}")
    out.append("}\n")
    return "".join(out)


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--check", action="store_true",
                        help="fail if the checked-in file differs from the output instead of writing it")
    args = parser.parse_args()
    with tarfile.open(test_data.archive("aarchmrs")) as tar:
        member = next(m for m in tar.getmembers() if m.name.split("/")[-1] == "Instructions.json")
        data = json.load(tar.extractfile(member))
    write_or_check(ROOT / OUTPUTS[0], generate(data), args.check)


if __name__ == "__main__":
    main()
