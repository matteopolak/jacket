// The vertex attribute procedure takes a stride of either integer type.
#import "Basic";
GL :: #import "GL";

recorded_stride: GL.GLsizei;

record :: (index: GL.GLuint, size: GL.GLint, type: GL.GLenum, normalized: GL.GLboolean, stride: GL.GLsizei, pointer: *void) #c_call {
    recorded_stride = stride;
}

main :: () {
    GL.gl.glVertexAttribPointer = record;

    unsigned_stride: u32 = 20;

    GL.glVertexAttribPointer(0, 3, GL.GL_FLOAT, GL.GL_FALSE, unsigned_stride, null);
    print("u32 stride recorded %\n", recorded_stride);
    assert(recorded_stride == 20);

    signed_stride: s32 = 36;

    GL.glVertexAttribPointer(1, 2, GL.GL_FLOAT, GL.GL_TRUE, signed_stride, null);
    print("s32 stride recorded %\n", recorded_stride);
    assert(recorded_stride == 36);
}
