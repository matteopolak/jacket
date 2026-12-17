// Original generic context-constant/module-alias mechanism; no name special case.
#import "Basic";
Original_Module :: #import "Iprof"(IMPORT_MODE = .CLIENT, MANUAL_MODE = true, USE_GRAPHICS = false);

#add_context _OriginalTools :: Original_Module;

main :: () {
    context._OriginalTools.init_runtime();
    context._OriginalTools.zones[0].name = "original context alias";
    context._OriginalTools.zones[0].initted = true;
    context._OriginalTools.zone_begin(0);
    context._OriginalTools.zone_end();
    context._OriginalTools.update(true);
    report := context._OriginalTools.create_report();

    assert(report.records.count == 1 && report.records[0].calls == 1);
    assert(report.records[0].zone == *context._OriginalTools.zones[0]);
    print("ok\n");
}
// Cites: [@jblow-stream-2020-07-23-compiler-lets-documenting-2, 0:45:34], [@jblow-stream-2022-10-21-finishing-documenting-compiler-stuff-starbucks, 2:29:16]
