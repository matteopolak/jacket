/* The context a synchronous native call borrows from its caller, kept per thread. */
#ifndef BINDING_CALLBACK_CONTEXT_H
#define BINDING_CALLBACK_CONTEXT_H

/* Makes `context` the calling thread's borrowed context and returns the one it replaces. */
void *binding_callback_context_enter(void *context);
/* Puts back `previous`, which `binding_callback_context_enter` returned; call it on every exit. */
void binding_callback_context_leave(void *previous);
/* The calling thread's borrowed context, or null. */
void *binding_callback_context_current(void);

#endif
