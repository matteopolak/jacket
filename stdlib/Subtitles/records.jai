#scope_module
Records :: #import "internal/subtitles/records";
#scope_export

// A parsed subtitle file. To free it, load it with a pool; see `load_subtitles_from_file`.
// Sources: [@jblow-stream-2025-07-28-sometimes-you-just-got-set-up, 0:00:00]
Subtitles :: struct {
    data: string;
    data_owned: bool;
    sections_by_name: H.Table(string, *Records.Scene);
    all_sections: [..] Records.Scene;
}
