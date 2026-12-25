#import "Basic";

// The SMTP server `mail_send` talks to, and how it logs in.
//
// `host` is a name or address and `port` is the TCP port; 0 uses the SMTP default (25). With `enable_ssl` the connection
// must be upgraded to TLS (STARTTLS) before anything else is sent, and the send fails when the server cannot; without it
// the whole exchange, credentials included, travels in clear text. `ssl_ca_bundle_path` names a file of trusted
// certificates, or is empty for libcurl's default. Login is attempted when `username` or `password` is set. Strings are
// borrowed for the call and never freed. `verbose_logging` makes libcurl print the protocol exchange to standard error.
// `timeout_milliseconds` limits the whole send, connecting and the transfer included, and `mail_send` fails when it runs out;
// 0 (the default) sets no limit. There is no option for a connection that starts as TLS (the `smtps` port 465 style): only
// STARTTLS is offered, which is what ports 25 and 587 use.
// Sources: [@kolin63/the_way_to_jai, examples/34/34.7_mailing.jai:27], [@ivo-balbaert/the_way_to_jai, examples/34/34.7_mailing.jai:27]
Mail_Server :: struct {
    host: string;
    port: int;
    enable_ssl: bool;
    ssl_ca_bundle_path: string;
    username: string;
    password: string;
    verbose_logging := false;
    timeout_milliseconds := 0;
}

// One email for `mail_send`.
//
// `from` and each entry of `to`, `cc` and `bcc` is one address, bare or in angle brackets, with a name before them if you
// like: `me@example.com`, `<me@example.com>` or `Me <me@example.com>`. The address alone goes into the envelope and the
// whole entry into the header, a name outside ASCII as RFC 2047 encoded words. An entry with anything else after the address is refused. At least one recipient across the three lists is needed, and `bcc` recipients get the message without
// being named in its headers. `body` is sent as UTF-8 text, or as HTML when `html` is set. Each entry of `attachments`
// is the path of a file that is read when the message is sent and added as a base64 attachment. Headers (`from`,
// `reply_to`, `subject`, the recipients) and attachment paths may not contain NUL, CR or LF. A `subject` outside ASCII is
// sent as RFC 2047 encoded words, and the message is dated when it is sent. The strings are borrowed and never freed.
// Sources: [@kolin63/the_way_to_jai, examples/34/34.7_mailing.jai:35], [@ivo-balbaert/the_way_to_jai, examples/34/34.7_mailing.jai:35]
Mail_Message :: struct {
    from: string;
    reply_to: string;
    to: [] string;
    cc: [] string;
    bcc: [] string;
    subject: string;
    body: string;
    attachments: [] string;
    html: bool;
}

// Sends `msg` through the SMTP server `smtp` and returns whether the server accepted it.
//
// The call blocks until the exchange is over, or until `smtp.timeout_milliseconds` has passed when that is set; with the
// default of 0 a stalled server is waited on for as long as libcurl allows. It does not retry and does not queue. Every failure returns false and logs one line through
// `context.logger` with the `.ERROR` flag: a header or host with a NUL, CR or LF (which would allow header injection), an
// empty recipient list, a port outside 0 to 65535, an attachment path that cannot be read, and anything libcurl or the
// server reports, in libcurl's wording. Environment proxies and `.netrc` files are ignored. The first call loads libcurl,
// so the `Curl` native library must be installed. Memory used during the call comes from temporary storage and is released
// before the call returns; the caller keeps ownership of everything it passed in.
//
// ```jai,no_run
// smtp: Mail_Server;
// smtp.host = "smtp.example.com";
// smtp.port = 587;
// smtp.enable_ssl = true;
// smtp.username = "robot";
// smtp.password = "secret";
//
// message: Mail_Message;
// message.from = "<robot@example.com>";
// message.to = .["<team@example.com>"];
// message.subject = "Nightly build";
// message.body = "The build finished.\r\n";
//
// if !mail_send(smtp, message) print("could not send the report\n");
// ```
// Sources: [@kolin63/the_way_to_jai, examples/34/34.7_mailing.jai:46], [@ivo-balbaert/the_way_to_jai, examples/34/34.7_mailing.jai:46]
mail_send :: (smtp: Mail_Server, msg: Mail_Message) -> bool {
    mark := get_temporary_storage_mark();

    defer set_temporary_storage_mark(mark);
    if !header_value(smtp.host) || !header_value(msg.from) || !header_value(msg.reply_to) || !header_value(msg.subject)
        return failure("Mail header or host contains an unsupported byte\n");
    if has_nul(smtp.username) || has_nul(smtp.password) || has_nul(smtp.ssl_ca_bundle_path)
        return failure("Mail C-string input contains NUL\n");
    if smtp.timeout_milliseconds < 0 return failure("invalid Mail timeout\n");
    if smtp.port < 0 || smtp.port > 65535 || msg.body.count < 0 || msg.to.count + msg.cc.count + msg.bcc.count == 0
        return failure("invalid Mail port, body or recipient list\n");

    sender, sender_ok := envelope_address(msg.from);
    if !sender_ok return failure("Mail address of the sender is not one address\n");

    R.one_time_init(*global_guard, #code {
        global_status = Curl_Api.curl_global_init(cast(Native_Long) Curl_Api.CURL_GLOBAL_DEFAULT);
    });
    if !check(global_status) return false;

    easy := Curl_Api.curl_easy_init();
    if !easy return failure("curl_easy_init failed\n");

    mime: *Curl_Api.curl_mime;
    headers: *Curl_Api.curl_slist;
    recipients: *Curl_Api.curl_slist;

    defer {
        Curl_Api.curl_easy_cleanup(easy);
        if mime Curl_Api.curl_mime_free(mime);
        Curl_Api.curl_slist_free_all(headers);
        Curl_Api.curl_slist_free_all(recipients);
    }

    url := sprint("smtp://%", smtp.host);

    defer free(url);
    if !check(Curl_Api.curl_easy_setopt(easy, .URL, temp_c_string(url))) return false;
    if smtp.port > 0 && !check(Curl_Api.curl_easy_setopt(easy, .PORT, cast(Native_Long) smtp.port)) return false;
    // Only caller-provided connection/auth fields are used. The library does not
    // load netrc credentials or inherit proxy configuration.
    if !check(Curl_Api.curl_easy_setopt(easy, .PROXY, temp_c_string(""))) return false;
    if !check(Curl_Api.curl_easy_setopt(easy, .NETRC, cast(Native_Long) 0)) return false;
    if !check(Curl_Api.curl_easy_setopt(easy, .NOSIGNAL, cast(Native_Long) 1)) return false;
    if !check(Curl_Api.curl_easy_setopt(easy, .VERBOSE, cast(Native_Long) smtp.verbose_logging)) return false;
    if smtp.timeout_milliseconds > 0 && !check(Curl_Api.curl_easy_setopt(easy, .TIMEOUT_MS, cast(Native_Long) smtp.timeout_milliseconds)) return false;

    ssl := Curl_Api.CURLUSESSL_NONE;
    if smtp.enable_ssl ssl = Curl_Api.CURLUSESSL_ALL;
    if !check(Curl_Api.curl_easy_setopt(easy, .USE_SSL, cast(Native_Long) ssl)) return false;
    if smtp.ssl_ca_bundle_path.count > 0 && !check(Curl_Api.curl_easy_setopt(easy, .CAINFO, temp_c_string(smtp.ssl_ca_bundle_path))) return false;

    if smtp.username.count > 0 || smtp.password.count > 0 {
        if !check(Curl_Api.curl_easy_setopt(easy, .USERNAME, temp_c_string(smtp.username))) return false;
        if !check(Curl_Api.curl_easy_setopt(easy, .PASSWORD, temp_c_string(smtp.password))) return false;
    }

    if !check(Curl_Api.curl_easy_setopt(easy, .MAIL_FROM, temp_c_string(sender))) return false;
    if !add_recipients(*recipients, msg.to) || !add_recipients(*recipients, msg.cc) || !add_recipients(*recipients, msg.bcc) return false;
    if !check(Curl_Api.curl_easy_setopt(easy, .MAIL_RCPT, recipients)) return false;
    if !add_date(*headers) return false;
    if !add_header(*headers, "From", .[msg.from]) || !add_header(*headers, "Subject", .[encoded_words(msg.subject)]) return false;
    if msg.reply_to.count > 0 && !add_header(*headers, "Reply-To", .[msg.reply_to]) return false;
    if msg.to.count > 0 && !add_header(*headers, "To", msg.to) return false;
    if msg.cc.count > 0 && !add_header(*headers, "Cc", msg.cc) return false;
    if !check(Curl_Api.curl_easy_setopt(easy, .HTTPHEADER, headers)) return false;

    mime = Curl_Api.curl_mime_init(easy);
    if !mime return failure("curl MIME allocation failed\n");

    body := Curl_Api.curl_mime_addpart(mime);
    if !body return failure("curl MIME body allocation failed\n");
    if !check(Curl_Api.curl_mime_data(body, msg.body.data, cast(Native_Size) msg.body.count)) return false;

    content_type := "text/plain; charset=utf-8";
    if msg.html content_type = "text/html; charset=utf-8";
    if !check(Curl_Api.curl_mime_type(body, temp_c_string(content_type))) return false;
    if !check(Curl_Api.curl_mime_encoder(body, temp_c_string("quoted-printable"))) return false;

    for path: msg.attachments {
        // The file's name is written into the part's header as it is.
        if !header_value(path) return failure("Mail attachment path contains an unsupported byte\n");

        part := Curl_Api.curl_mime_addpart(mime);
        if !part return failure("curl MIME attachment allocation failed\n");
        if !check(Curl_Api.curl_mime_filedata(part, temp_c_string(path))) return false;
        if !check(Curl_Api.curl_mime_type(part, temp_c_string("application/octet-stream"))) return false;
        if !check(Curl_Api.curl_mime_encoder(part, temp_c_string("base64"))) return false;
    }

    if !check(Curl_Api.curl_easy_setopt(easy, .MIMEPOST, mime)) return false;

    return check(Curl_Api.curl_easy_perform(easy));
}

#scope_file
Curl_Api :: #import "internal/bindings/curl-api";
R :: #import "Runtime_Support";
#import "Base64";

#if OS == .WINDOWS || size_of(*void) == 4 Native_Long :: s32;
else Native_Long :: s64;

#if size_of(*void) == 4 Native_Size :: u32;
else Native_Size :: u64;
global_guard: s32;
global_status: Curl_Api.CURLcode = .FAILED_INIT;

failure :: (message: string) -> bool {
    context.logger(message, context.logger_data, Log_Info.{ common_flags = .ERROR });
    return false;
}

check :: (code: Curl_Api.CURLcode) -> bool {
    if code == .OK return true;
    description := Curl_Api.curl_easy_strerror(code);
    if description return failure(to_string(description));
    return failure("libcurl operation failed\n");
}

has_nul :: (value: string) -> bool {
    for byte: value if byte == 0 return true;
    return false;
}

header_value :: (value: string) -> bool {
    for byte: value if byte == 0 || byte == 10 || byte == #char "\r" return false;
    return true;
}

append_list :: (list: **Curl_Api.curl_slist, value: string) -> bool {
    next := Curl_Api.curl_slist_append(list.*, temp_c_string(value));
    if !next return failure("curl string-list allocation failed\n");
    list.* = next;
    return true;
}

// The address `value` names for the envelope, in angle brackets and temporary storage: what stands inside the brackets
// that end it, or all of it when it has none. Fails unless that is one address, since anything after it would reach the
// server as a parameter of `MAIL FROM` or `RCPT TO`. `<>`, the sender of a bounce, is an address with nothing in it.
envelope_address :: (value: string) -> address: string, ok: bool, name: string {
    quoted := false;
    opening := -1;
    closing := -1;
    i := 0;

    while i < value.count {
        byte := value[i];

        if quoted {
            if byte == #char "\\" i += 1;
            else if byte == #char "\"" quoted = false;
        } else if byte == #char "\"" {
            quoted = true;
        } else if byte == #char "<" {
            if opening >= 0 return "", false;
            opening = i;
        } else if byte == #char ">" {
            if closing >= 0 return "", false;
            closing = i;
        }

        i += 1;
    }

    if quoted return "", false;

    address := value;
    name: string;

    if opening >= 0 || closing >= 0 {
        if opening < 0 || closing != value.count - 1 return "", false;

        address = .{ closing - opening - 1, value.data + opening + 1 };
        name = .{ opening, value.data };
        while name && (name[0] == #char " " || name[0] == #char "\t") name = advance(name);
        while name && (name[name.count - 1] == #char " " || name[name.count - 1] == #char "\t") name.count -= 1;
    } else if !address {
        return "", false;
    }

    // Spaces may only stand inside a quoted local part.
    quoted = false;
    i = 0;

    while i < address.count {
        byte := address[i];

        if byte == #char "\"" quoted = !quoted;
        else if quoted && byte == #char "\\" i += 1;
        else if !quoted && (byte <= 32 || byte == 127) return "", false;

        i += 1;
    }

    return tprint("<%>", address), true, name;
}

// `value`, a sender or recipient `envelope_address` accepted, as a header names it: a name outside ASCII or too long becomes
// encoded words with the address on the next line. In temporary storage when it differs.
header_address :: (value: string) -> string {
    address, _, name := envelope_address(value);
    if stands_as_written(name) return value;

    // Quotes and their escapes belong to the header's syntax, not to the name: encoded words stand without them.
    if name.count > 1 && name[0] == #char "\"" && name[name.count - 1] == #char "\"" {
        plain: [..] u8;
        plain.allocator = temp;

        escaped := false;

        for i: 1..name.count - 2 {
            // The character after a backslash stands for itself, a backslash too.
            if !escaped && name[i] == #char "\\" && i < name.count - 2 {
                escaped = true;
                continue;
            }

            escaped = false;
            array_add(*plain, name[i]);
        }

        name = cast(string) plain;
    }

    return tprint("%\r\n %", encoded_words(name), address);
}

add_recipients :: (list: **Curl_Api.curl_slist, values: [] string) -> bool {
    for value: values {
        if !header_value(value) return failure("Mail recipient contains an unsupported byte\n");

        address, ok := envelope_address(value);
        if !ok || address == "<>" return failure("Mail address of a recipient is not one address\n");
        if !append_list(list, address) return false;
    }

    return true;
}

// RFC 5322 3.6 requires the time the message was written.
add_date :: (list: **Curl_Api.curl_slist) -> bool {
    DAYS :: string.["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
    MONTHS :: string.["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

    now := to_calendar(current_time_consensus(), .UTC);
    day := now.day_of_month_starting_at_0 + 1;

    return append_list(list, tprint("Date: %, % % % %:%:% +0000", DAYS[now.day_of_week_starting_at_0], formatInt(day, minimum_digits = 2), MONTHS[now.month_starting_at_0], now.year, formatInt(now.hour, minimum_digits = 2), formatInt(now.minute, minimum_digits = 2), formatInt(now.second, minimum_digits = 2)));
}

// Whether `value` can stand in a header unchanged: it is ASCII, and short enough to leave room for the rest of its line,
// which RFC 5322 limits to 998 bytes.
stands_as_written :: (value: string) -> bool {
    if value.count > 600 return false;
    for byte: value if byte >= 0x80 return false;
    return true;
}

// `value` as it may stand in a header: itself when it can, else RFC 2047 encoded words on folded lines.
// The result is in temporary storage.
encoded_words :: (value: string) -> string {
    if stands_as_written(value) return value;

    // 39 bytes make 52 of base64 and a word of 64, which fits a 78 column line after "Subject: ".
    WORD_BYTES :: 39;

    builder: String_Builder;
    builder.allocator = temp;
    start := 0;

    while start < value.count {
        end := min(start + WORD_BYTES, value.count);

        // A word holds whole characters: step back off a UTF-8 continuation byte.
        while end < value.count && end > start + 1 && (value[end] & 0xc0) == 0x80 end -= 1;

        if start > 0 append(*builder, "\r\n ");

        chunk := base64_encode(.{ end - start, value.data + start },, temp);

        print_to_builder(*builder, "=?UTF-8?B?%?=", chunk);
        start = end;
    }

    return builder_to_string(*builder,, temp);
}

add_header :: (list: **Curl_Api.curl_slist, name: string, values: [] string) -> bool {
    builder: String_Builder;

    defer free_buffers(*builder);
    append(*builder, name);
    append(*builder, ": ");

    length := name.count + 2; // of the line so far

    // The values were checked by `mail_send`; encoded words have folds of their own.
    for value, index: values {
        entry := value;

        if name != "Subject" {
            if !header_value(value) return failure("Mail header contains an unsupported byte\n");
            entry = header_address(value);
        }

        if index > 0 {
            folded := entry.data != value.data || length + 2 + entry.count > 78;

            append(*builder, ifx folded then ",\r\n " else ", ");
            length = ifx folded then 1 else length + 2;
        }

        append(*builder, entry);
        length += entry.count;
    }

    if builder.failed return failure("Mail header allocation failed\n");

    line := builder_to_string(*builder);

    defer free(line);

    return append_list(list, line);
}
