#scope_module

// Says why the clipboard's text could not be read, and gives the empty text in its place.
unreadable :: (message: string) -> string {
    context.logger(message, context.logger_data, Log_Info.{ common_flags = .ERROR });

    return alloc_string(0);
}
