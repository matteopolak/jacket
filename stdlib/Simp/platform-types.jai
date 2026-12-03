// The parts of Simp's records that depend on `render_api`. Only OpenGL has any state.

#if render_api == .OPENGL {
    Texture_Platform_Specific :: struct {
        gl_handle: GLuint;
    }

    Shader_Platform :: struct {
        gl_handle: GLuint;

        // Attribute and uniform locations; -1 means the shader does not have it.
        position_loc: GLint = -1;
        color_scale_loc: GLint = -1;
        normal_loc: GLint = -1;
        tangent_loc: GLint = -1;
        uv_0_loc: GLint = -1;
        uv_1_loc: GLint = -1;

        diffuse_texture_loc: GLint = -1;

        alpha_blend := false;
    }

    // State of an asynchronous read-back: a staging texture, a pixel buffer and two framebuffers.
    Pixel_Read_Platform :: struct {
        dest_size: s64;

        intermediate_texture: Texture;
        pbo: GLuint;
        src_fbo_handle: GLuint;
        dest_fbo_handle: GLuint;
    }
} else {
    Texture_Platform_Specific :: struct {}
    Shader_Platform :: struct {}
    Pixel_Read_Platform :: struct {}
}

Backend_Platform_Specific :: struct {}
Window_Info_Platform_Specific :: struct {}
