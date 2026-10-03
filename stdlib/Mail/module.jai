// Sending email through an SMTP server.
//
// Fill in a `Mail_Server` and a `Mail_Message` and call `mail_send`, which delivers the message with libcurl and returns
// whether the server accepted it. It blocks until the exchange is over, reports failures through `context.logger` and
// its result rather than stopping the program, and borrows every string it is given. See `mail_send` for what is
// checked up front and how TLS is used.

// test: skip_on(.WASM, reason = "sends mail through libcurl, which has no wasm build")

#scope_file
#load "mail.jai";
