// A small Schroeder reverb: parallel comb filters into series all-pass filters, one set per ear
// with slightly different lengths for width. Memory comes from one allocation in `init_reverb`.

REVERB_COMBS :: 4;
REVERB_ALLPASS :: 2;

// A delay line with feedback.
Delay :: struct {
    start: s64; // into Reverb.memory
    length: s64;
    at: s64;
    filter: float; // damping state (combs)
}

// The reverb's state: delay lines for the left and right ear.
Reverb :: struct {
    memory: [] float32;
    combs: [2][REVERB_COMBS] Delay;
    allpass: [2][REVERB_ALLPASS] Delay;
    feedback: float = 0.84; @range(0,0.98)
    damping: float = 0.25; @range(0,1)
    input_gain: float = 0.02;
}

// Lengths in frames at 44.1 kHz (the classic Freeverb tuning); the right ear adds 23.
REVERB_COMB_LENGTHS :: s64.[1116, 1188, 1277, 1356];
REVERB_ALLPASS_LENGTHS :: s64.[556, 441];

// Allocates the delay lines for a sample rate.
init_reverb :: (reverb: *Reverb, sample_rate: s32) {
    feedback := reverb.feedback;
    damping := reverb.damping;

    reverb.* = .{};
    reverb.feedback = feedback;
    reverb.damping = damping;

    total: s64;
    lengths: [2][REVERB_COMBS + REVERB_ALLPASS] s64;

    for ear: 0..1 {
        for i: 0..REVERB_COMBS - 1 {
            lengths[ear][i] = max(cast(s64) 1, (REVERB_COMB_LENGTHS[i] + ear * 23) * sample_rate / 44100);
            total += lengths[ear][i];
        }

        for i: 0..REVERB_ALLPASS - 1 {
            lengths[ear][REVERB_COMBS + i] = max(cast(s64) 1, (REVERB_ALLPASS_LENGTHS[i] + ear * 23) * sample_rate / 44100);
            total += lengths[ear][REVERB_COMBS + i];
        }
    }

    reverb.memory = NewArray(total, float32);

    cursor: s64;

    for ear: 0..1 {
        for i: 0..REVERB_COMBS - 1 {
            reverb.combs[ear][i] = .{ start = cursor, length = lengths[ear][i] };
            cursor += lengths[ear][i];
        }

        for i: 0..REVERB_ALLPASS - 1 {
            reverb.allpass[ear][i] = .{ start = cursor, length = lengths[ear][REVERB_COMBS + i] };
            cursor += lengths[ear][REVERB_COMBS + i];
        }
    }
}

// Releases the delay memory.
free_reverb :: (reverb: *Reverb) {
    array_free(reverb.memory);
    reverb.* = .{};
}

#scope_module

// Adds the reverb of the buses' sends to the master block. The sends were summed into the master
// block already; the reverb takes the master block's mono mix of the sending buses as its input.
run_reverb :: (mixer: *Mixer, master: *float32, frames: s64, level: float) {
    reverb := *mixer.reverb;
    stride := MIX_BLOCK * 2;

    for f: 0..frames - 1 {
        // Input: each bus's mono signal times its send.
        input := 0.0;

        for bus: 1..MAX_BUSES - 1 {
            send := mixer.buses[bus].reverb_send;
            if send > 0 input += (mixer.scratch[bus * stride + f * 2] + mixer.scratch[bus * stride + f * 2 + 1]) * 0.5 * send * mixer.buses[bus].volume;
        }

        input *= reverb.input_gain;

        for ear: 0..1 {
            sum := 0.0;

            for i: 0..REVERB_COMBS - 1 {
                comb := *reverb.combs[ear][i];
                slot := comb.start + comb.at;
                delayed := reverb.memory[slot];

                comb.filter = delayed * (1 - reverb.damping) + comb.filter * reverb.damping;
                reverb.memory[slot] = input + comb.filter * reverb.feedback;
                comb.at += 1;
                if comb.at >= comb.length comb.at = 0;

                sum += delayed;
            }

            for i: 0..REVERB_ALLPASS - 1 {
                line := *reverb.allpass[ear][i];
                slot := line.start + line.at;
                buffered := reverb.memory[slot];

                reverb.memory[slot] = sum + buffered * 0.5;
                line.at += 1;
                if line.at >= line.length line.at = 0;

                sum = buffered - sum;
            }

            master[f * 2 + ear] += sum * level;
        }
    }
}
