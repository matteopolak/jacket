#import "Extensions/UI";

// Everything the window shows is declared once in `build`. What changes is a signal: widgets read
// the ones they depend on, and the actions below set them. `sync` copies the playback engine's
// state (which is plain data, owned by `playback.jai`) into signals after every action and tick.
App :: struct {
    library: Library;
    queue: Queue;
    playback: Playback;
    wave: Waveform;
    lyrics: [..] Lyric;
    offline: bool;

    selected: *Signal(s64);
    status: *Signal(string);
    error: *Signal(string);
    position: *Signal(float64);
    paused: *Signal(bool);
    volume: *Signal(float);
    wave_ready: *Signal(bool);
    lyrics_rev: *Signal(int); // changes when `lyrics` is replaced
    queue_rev: *Signal(int); // changes when queue entries are added, removed or reordered
    queue_cursor: *Signal(s64);
    shuffle: *Signal(bool);
    repeat: *Signal(Repeat);
    split: *Signal(float);
    tick: *Signal(int); // the playback pump's timer sets this to re-arm itself
    current_lyric: *Memo(s64);
}

// What a row of a library, lyric or queue list needs to act on its entry.
Row_Ref :: struct {
    app: *App;
    index: s64;
}

PUMP_SECONDS :: 0.01;

sync :: (app: *App) {
    p := *app.playback;

    set(app.position, p.position);
    set(app.paused, p.paused);
    set(app.volume, p.volume);
    set(app.error, p.error);
}

sync_queue :: (app: *App) {
    set(app.queue_cursor, app.queue.cursor);
    set(app.queue_rev, peek(app.queue_rev) + 1);
}

select_track :: (app: *App, index: s64) {
    if index < 0 || index >= app.library.tracks.count return;

    set(app.selected, index);
    set(app.status, "");
    track := app.library.tracks[index];

    free_lyrics(*app.lyrics);
    text, ok := read_entire_file(sidecar_path(track.path));
    if ok {
        app.lyrics = parse_lyrics(text);
        free(text);
    }

    set(app.lyrics_rev, peek(app.lyrics_rev) + 1);
    set(app.wave_ready, false);
    if !start_waveform(*app.wave, track.path) set(app.status, "Cannot start waveform worker.");
    if !app.offline open_track(*app.playback, track.path);

    sync(app);
}

play_next :: (app: *App, automatic := false) {
    if advance(*app.queue, automatic) {
        select_track(app, current_track(*app.queue));
        sync_queue(app);
    } else {
        if !app.playback.paused toggle_pause(*app.playback);
        set(app.status, "End of queue");
        sync(app);
    }
}

// Runs from the pump timer: feed the device, notice the end of a track, collect the waveform.
tick :: (app: *App) {
    if pump(*app.playback) && !app.playback.paused play_next(app, true);
    if !peek(app.wave_ready) set(app.wave_ready, poll_waveform(*app.wave));

    sync(app);
    set(app.tick, peek(app.tick) + 1);
}

build :: (app: *App) {
    app.selected = create_signal(cast(s64) -1);
    app.status = create_signal("");
    app.error = create_signal("");
    app.position = create_signal(cast(float64) 0);
    app.paused = create_signal(true);
    app.volume = create_signal(app.playback.volume);
    app.wave_ready = create_signal(false);
    app.lyrics_rev = create_signal(0);
    app.queue_rev = create_signal(0);
    app.queue_cursor = create_signal(app.queue.cursor);
    app.shuffle = create_signal(app.queue.shuffle);
    app.repeat = create_signal(app.queue.repeat);
    app.split = create_signal(cast(float) 330);
    app.tick = create_signal(0);

    app.current_lyric = create_memo(app, (app: *App) -> s64 {
        get(app.lyrics_rev);
        return lyric_at(app.lyrics, cast(s64) (get(app.position) * 1000));
    });

    // Playback pulls from the mixer when pumped, so it needs a steady pump. Each run of
    // this effect arms one timer; the effect runs again when the timer's handler sets `tick`.
    if !app.offline {
        create_effect(app, (app: *App) {
            get(app.tick);
            after(PUMP_SECONDS, handler(app, tick));
        });
    }

    for column(.{ gap = 10, padding = 14 }) {
        label("Music", .{ size = 26 });

        for row(.{ gap = 8, align = .CENTER }) {
            play := button("Play", .{ variant = .PRIMARY, on_click = handler(app, on_play) });

            bind_text(play, app, (app: *App) -> string {
                return ifx get(app.paused) then "Play" else "Pause";
            });

            button("Next", .{ on_click = handler(app, (app: *App) {
                play_next(app);
            }) });
            button("-10s", .{ on_click = handler(app, (app: *App) {
                seek_by(app, -10);
            }) });
            button("+10s", .{ on_click = handler(app, (app: *App) {
                seek_by(app, 10);
            }) });
            button("Volume -", .{ on_click = handler(app, (app: *App) {
                set_volume(app, app.playback.volume - 0.1);
            }) });
            button("Volume +", .{ on_click = handler(app, (app: *App) {
                set_volume(app, app.playback.volume + 0.1);
            }) });

            label_with(app, (app: *App) -> string {
                return tprint("% percent", cast(int) (get(app.volume) * 100));
            });
        }

        for row(.{ gap = 12 }) {
            checkbox(app.shuffle, "Shuffle", handler(app, (app: *App) {
                app.queue.shuffle = peek(app.shuffle);
            }));

            repeat := button("Repeat: OFF", .{ on_click = handler(app, on_repeat) });

            bind_text(repeat, app, (app: *App) -> string {
                return tprint("Repeat: %", get(app.repeat));
            });

            label_with(app, (app: *App) -> string {
                return tprint("% tracks | % ms", app.library.tracks.count, cast(s64) (get(app.position) * 1000));
            }, .{ muted = true });
        }

        show(app, (app: *App) -> bool {
            return get(app.error).count > 0;
        },
            (app: *App) {
                label_with(app, (app: *App) -> string {
                    return get(app.error);
                });
            });
        show(app, (app: *App) -> bool {
            return get(app.status).count > 0;
        },
            (app: *App) {
                label_with(app, (app: *App) -> string {
                    return get(app.status);
                });
            });
        for app.library.errors label(it, .{ muted = true });

        for pane: split(.HORIZONTAL, app.split) {
            if pane == 0 library_pane(app);
            else detail_pane(app);
        }
    }
}

on_play :: (app: *App) {
    p := *app.playback;

    if !p.opened {
        if current_track(*app.queue) >= 0 select_track(app, current_track(*app.queue));
        else if app.queue.items.count play_next(app);
        else set(app.status, "Choose a recording or add one to the queue.");
    } else {
        if p.paused && p.position >= cast(float64) p.reader.frames / p.reader.rate seek_playback(p, 0);
        toggle_pause(p);
    }

    sync(app);
}

on_repeat :: (app: *App) {
    if app.queue.repeat == .OFF app.queue.repeat = .ALL;
    else if app.queue.repeat == .ALL app.queue.repeat = .ONE;
    else app.queue.repeat = .OFF;

    set(app.repeat, app.queue.repeat);
}

seek_by :: (app: *App, seconds: float64) {
    seek_playback(*app.playback, app.playback.position + seconds);
    sync(app);
}

set_volume :: (app: *App, volume: float) {
    app.playback.volume = clamp(volume, 0.0, 1.0);
    sync(app);
}

library_pane :: (app: *App) {
    for column(.{ gap = 6, padding = 6, grow = 1 }) {
        label("Library — select to play; + adds to queue", .{ size = 14 });

        // The library is scanned before the window opens and does not change, so its rows are
        // plain declarations; only whether one is selected is bound.
        for scroll(.{ grow = 1 }) {
            for track, i: app.library.tracks {
                ref := scoped_new(Row_Ref);
                ref.* = .{ app, i };

                for row(.{ gap = 6 }) {
                    button("+", .{ on_click = handler(ref, (ref: *Row_Ref) {
                        enqueue(*ref.app.queue, ref.index);
                        sync_queue(ref.app);
                    }) });

                    list_item(tprint("% / % / %", track.artist, track.album, track.title), .{
                        selected = source(ref, (ref: *Row_Ref) -> bool {
                            return get(ref.app.selected) == ref.index;
                        }),
                        on_click = handler(ref, (ref: *Row_Ref) {
                            app := ref.app;

                            enqueue(*app.queue, ref.index);
                            app.queue.cursor = app.queue.items.count - 1;
                            select_track(app, ref.index);
                            sync_queue(app);
                        }),
                    });
                }
            }
        }
    }
}

detail_pane :: (app: *App) {
    for column(.{ gap = 8, padding = 10, grow = 1 }) {
        show(app, (app: *App) -> bool {
            return get(app.selected) >= 0;
        }, build_track_detail,
            (app: *App) {
                label("Choose a recording from the library");
            });

        label("Queue", .{ size = 18 });

        for scroll(.{ grow = 1 }) {
            // Rows are rebuilt together when the queue changes; their keys carry its revision.
            each(app, (app: *App) -> int {
                get(app.queue_rev);
                return app.queue.items.count;
            },
                (app: *App, i: int) -> u64 {
                    return (cast(u64) peek(app.queue_rev) << 24) | cast(u64) i;
                },
                queue_row);
        }
    }
}

build_track_detail :: (app: *App) {
    label_with(app, (app: *App) -> string {
        return app.library.tracks[get(app.selected)].title;
    }, .{ size = 22 });
    label_with(app, (app: *App) -> string {
        return track_summary(app.library.tracks[get(app.selected)]);
    }, .{ muted = true });
    waveform_widget(app);
    label("Click waveform to seek", .{ muted = true });

    for scroll(.{ height = 150 }) {
        show(app, (app: *App) -> bool {
            get(app.lyrics_rev);
            return app.lyrics.count == 0;
        },
            (app: *App) {
                label("No synced lyrics (.lrc)", .{ muted = true });
            });

        each(app, (app: *App) -> int {
            get(app.lyrics_rev);
            return app.lyrics.count;
        },
            (app: *App, i: int) -> u64 {
                return (cast(u64) peek(app.lyrics_rev) << 24) | cast(u64) i;
            },
            lyric_row);
    }
}

lyric_row :: (app: *App, item: *Each_Item) {
    ref := scoped_new(Row_Ref);
    ref.* = .{ app, peek(item.index) };

    list_item(app.lyrics[ref.index].text, .{
        selected = source(ref, (ref: *Row_Ref) -> bool {
            return get(ref.app.current_lyric) == ref.index;
        }),
        on_click = handler(ref, (ref: *Row_Ref) {
            seek_playback(*ref.app.playback, cast(float64) ref.app.lyrics[ref.index].milliseconds / 1000);
            sync(ref.app);
        }),
    });
}

queue_row :: (app: *App, item: *Each_Item) {
    ref := scoped_new(Row_Ref);
    ref.* = .{ app, peek(item.index) };

    for row(.{ gap = 6 }) {
        list_item(app.library.tracks[app.queue.items[ref.index]].title, .{
            selected = source(ref, (ref: *Row_Ref) -> bool {
                return get(ref.app.queue_cursor) == ref.index;
            }),
            on_click = handler(ref, (ref: *Row_Ref) {
                app := ref.app;
                app.queue.cursor = ref.index;
                select_track(app, app.queue.items[ref.index]);
                sync_queue(app);
            }),
        });

        button("Remove", .{ on_click = handler(ref, (ref: *Row_Ref) {
            if remove_queued(*ref.app.queue, ref.index) sync_queue(ref.app);
        }) });
    }
}

waveform_widget :: (app: *App) {
    node := widget(.LEAF, .BUTTON, .{ height = 100 });

    set_label(node, "Waveform");
    node.pointer = true;
    node.focusable = true;
    node.paint = paint_waveform;
    node.paint_data = app;
    node.paint_size = .{ 400, 100 };

    seek := scoped_new(Wave_Seek);
    seek.* = .{ app, node };
    node.on_click = handler(seek, (seek: *Wave_Seek) {
        app := seek.app;
        selected := peek(app.selected);

        if selected < 0 return;

        fraction := clamp((current_ui().input.mouse_x - seek.node.rect.x) / max(1.0, seek.node.rect.w), 0.0, 1.0);
        track := app.library.tracks[selected];

        seek_playback(*app.playback, cast(float64) track.frames / track.rate * fraction);
        sync(app);
    });
}

Wave_Seek :: struct {
    app: *App;
    node: *Node;
}

// Reads the waveform, the selection and the position while painting, so a change to any of them
// repaints this leaf alone.
paint_waveform :: (ui: *UI_State, node: *Node) {
    app := cast(*App) node.paint_data;

    draw_rect(ui, node.rect, theme().surface_raised, 4);
    if !get(app.wave_ready) || !app.wave.ok return;

    r := node.rect;

    for peak, i: app.wave.peaks {
        height := max(1.0, peak * (r.h - 8));
        draw_rect(ui, .{ r.x + cast(float) i * r.w / 128, r.y + (r.h - height) / 2, max(1.0, r.w / 128 - 1), height }, theme().accent);
    }

    selected := get(app.selected);
    position := get(app.position);

    if selected >= 0 {
        track := app.library.tracks[selected];
        fraction := cast(float) (position * track.rate / track.frames);
        draw_rect(ui, .{ r.x + clamp(fraction, 0.0, 1.0) * r.w, r.y, 2, r.h }, rgb(255, 220, 120));
    }
}

close_app :: (app: *App) {
    finish_waveform(*app.wave);
    close_playback(*app.playback);
    free_lyrics(*app.lyrics);
    array_free(app.queue.items);
    free_library(*app.library);
}
