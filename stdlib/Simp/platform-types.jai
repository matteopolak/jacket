#if render_api == .OPENGL {
    // The OpenGL state of a [Texture].
    Texture_Platform_Specific :: struct {
        gl_handle: GLuint;
    }

    // The OpenGL state of a [Shader]: the program and the locations of its attributes and uniforms,
    // each -1 when the program has none.
    Shader_Platform :: struct {
        gl_handle: GLuint;
        position_loc: GLint = -1;
        color_scale_loc: GLint = -1;
        normal_loc: GLint = -1;
        tangent_loc: GLint = -1;
        uv_0_loc: GLint = -1;
        uv_1_loc: GLint = -1;
        diffuse_texture_loc: GLint = -1;
        alpha_blend := false;
    }

    // The OpenGL state of a [Pixel_Read]: the staging texture, the pixel buffer and the framebuffers
    // that copy a render target into it.
    Pixel_Read_Platform :: struct {
        dest_size: s64;
        intermediate_texture: Texture;
        pbo: GLuint;
        src_fbo_handle: GLuint;
        dest_fbo_handle: GLuint;
    }
} else {
    #assert render_api == .NONE, "the Simp spec supplies texture layouts for OPENGL and NONE only";
    // Without a graphics API a [Texture] has no extra state.
    Texture_Platform_Specific :: struct {}
    // Without a graphics API a [Shader] has no extra state.
    Shader_Platform :: struct {}
    // Without a graphics API a [Pixel_Read] has no extra state.
    Pixel_Read_Platform :: struct {}
}
