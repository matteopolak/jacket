#import "Basic";
#import "String";
M :: #import "Mail";

errors: s64;
path_refused: bool;
address_refused: bool;

capture :: (message: string, data: *void, info: Log_Info) {
    assert(message.count > 0 && (info.common_flags & .ERROR) != 0);
    errors += 1;
    if contains(message, "attachment path") path_refused = true;
    if contains(message, "Mail address") address_refused = true;
}

to_words :: (count: s64) -> [] string {
    words := NewArray(count, string);

    for *words it.* = "word";

    return words;
}

to_name :: (count: s64) -> string {
    name := alloc_string(count);

    for *name it.* = #char "n";

    return name;
}

main :: () {
    args := get_command_line_arguments();

    defer array_free(args);
    assert(args.count == 4);
    assert(type_info(M.Mail_Server).name == "Mail_Server" && type_info(M.Mail_Message).name == "Mail_Message");
    port, valid, rest := string_to_int(args[1], 10, s64);

    assert(valid && rest.count == 0 && port > 0 && port <= 65535);
    smtp: M.Mail_Server;
    smtp.host = "127.0.0.1";
    smtp.port = port;
    smtp.enable_ssl = args[3] == "tls";
    if args[3] == "stall" smtp.timeout_milliseconds = 300;

    if args[3] == "auth" {
        smtp.username = "portable-user";
        smtp.password = "portable-password";
    }

    message: M.Mail_Message;
    message.from = "Zoë Sender <sender@example.invalid>";
    message.reply_to = "<reply@example.invalid>";
    message.to = .["<to@example.invalid>", "\"Ñandú, the second <person> with a name too long for one encoded word\" <second@example.invalid>"];
    message.cc = .["<cc@example.invalid>", "\"Zoë \\\\ \\\"Co\\\"\" <co@example.invalid>"];
    message.bcc = .["<bcc@example.invalid>"];
    message.subject = "Portable stdlib: π ≈ 3.14159, and a subject long enough to need more than one encoded word";
    message.body = "portable π body\r\n";
    message.html = args[3] != "plain";
    message.attachments = .[args[2]];

    if args[3] == "long" {
        // Every line of a header has to stay below the limit of RFC 5322.
        people := NewArray(100, string);

        for *people it.* = sprint("Person % <person-%@example.invalid>", it_index, it_index);

        message.to = people;
        message.cc = people;
        message.bcc = .[];
        message.subject = join(..to_words(300), separator = " ");
        message.from = sprint("% <sender@example.invalid>", to_name(1200));
    }

    previous := context.logger;

    context.logger = capture;
    defer context.logger = previous;
    invalid := message;
    invalid.subject = "invalid\r\nInjected: header";
    assert(!M.mail_send(smtp, invalid) && errors > 0);
    errors = 0;

    // Text after an address would reach the server as a parameter of `RCPT TO` or `MAIL FROM`.
    for string.["<b@example.invalid> NOTIFY=NEVER", "b@example.invalid NOTIFY=NEVER", "<b@example.invalid> x <c@example.invalid>", "<b@example.invalid", "b@example.invalid>", "Name <b@example.invalid> ORCPT=x", "<>", ""] {
        injected := message;
        injected.to = .[it];
        address_refused = false;
        assert(!M.mail_send(smtp, injected) && address_refused, "accepted the recipient '%'", it);
        injected = message;
        injected.from = it;
        address_refused = false;
        // An empty sender, `<>`, is what a bounce is sent from.
        if it != "<>" assert(!M.mail_send(smtp, injected) && address_refused, "accepted the sender '%'", it);
    }

    errors = 0;

    // The file's name goes into a part header, so it may not end the line.
    named := message;
    named.attachments = .["missing\"\r\nInjected: header"];
    assert(!M.mail_send(smtp, named) && path_refused);
    errors = 0;
    sent := M.mail_send(smtp, message);
    if args[3] == "reject" || args[3] == "tls" || args[3] == "stall" assert(!sent && errors > 0);
    else assert(sent && errors == 0);

    print("ok\n");
}
