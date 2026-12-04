// Speaker pairs for 5.1 and 7.1 output, in a ring around the listener. The player picks one of the two
// for `arcs` when it opens the output; the inverse matrices are filled in when panning is set up.

// The arcs between neighbouring speakers of the 6-channel layout, which sounds are panned along.
arcs_6ch := Vbap_Arc.[
    .{ .CENTER, .FRONT_LEFT, .{} },
    .{ .FRONT_LEFT, .REAR_LEFT, .{} },
    .{ .REAR_LEFT, .REAR_RIGHT, .{} },
    .{ .REAR_RIGHT, .FRONT_RIGHT, .{} },
    .{ .FRONT_RIGHT, .CENTER, .{} }
];

// The arcs between neighbouring speakers of the 8-channel layout, which sounds are panned along.
arcs_8ch := Vbap_Arc.[
    .{ .CENTER, .FRONT_LEFT, .{} },
    .{ .FRONT_LEFT, .REAR_LEFT, .{} },
    .{ .REAR_LEFT, .EXTEND_LEFT, .{} },
    .{ .EXTEND_LEFT, .EXTEND_RIGHT, .{} },
    .{ .EXTEND_RIGHT, .REAR_RIGHT, .{} },
    .{ .REAR_RIGHT, .FRONT_RIGHT, .{} },
    .{ .FRONT_RIGHT, .CENTER, .{} }
];

// The arcs of the speaker layout in use.
arcs: [] Vbap_Arc;
