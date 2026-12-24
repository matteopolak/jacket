// The move generator against the published counts of the usual test positions
// (chessprogramming.org, "Perft Results").

#import "Basic";
#import "Extensions/Testing";
#import,dir "../chess";

Case :: struct {
    fen: string;
    counts: [] int; // by depth, from 1
}

CASES :: Case.[
    .{ START_FEN, int.[20, 400, 8902, 197281] },
    .{ "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1", int.[48, 2039, 97862] },
    .{ "8/2p5/3p4/KP5r/1R3p1k/8/4P1P1/8 w - - 0 1", int.[14, 191, 2812, 43238] },
    .{ "r3k2r/Pppp1ppp/1b3nbN/nP6/BBP1P3/q4N2/Pp1P2PP/R2Q1RK1 w kq - 0 1", int.[6, 264, 9467] },
    .{ "rnbq1k1r/pp1Pbppp/2p5/8/2B5/8/PPP1NnPP/RNBQK2R w KQ - 1 8", int.[44, 1486, 62379] },
];

perft_matches_the_published_counts :: (t: *Test) {
    for test: CASES {
        position, ok := from_fen(test.fen);

        require(ok, test.fen);

        for expected, depth: test.counts {
            expect_equal(perft(*position, depth + 1), expected, test.fen);
        }
    }
} @test
