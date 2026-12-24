// The client's cookie jar (RFC 6265 5): cookies a server set are sent back to the hosts and
// paths they belong to, until they expire. It is off unless a [Client] has one:
//
// ```jai,skip_on(wasm)
// jar: Cookie_Jar;
// defer free(*jar);
//
// api: Client;
// api.cookie_jar = *jar;
// ```
//
// Redirects pick the cookies again for each URL, so a cookie never follows one to a host it
// does not belong to. A request that sets its own `Cookie` header is sent as written.

// Cookies kept between requests. A zeroed jar is empty and ready; [free] releases it. Several
// clients may share one. It is not synchronized: use it from one thread.
//
// There is no public suffix list. A `Domain` of one label (`com`) is refused, but a shared
// suffix of two labels (`co.uk`) is not recognized, so do not share a jar between sites under
// such a suffix that do not trust each other.
//
// ```jai,skip_on(wasm)
// jar: Cookie_Jar;
// defer free(*jar);
//
// assert(store_cookie(*jar, "https://www.example.com/", "id=1; Domain=example.com"));
// assert(!store_cookie(*jar, "https://www.example.com/", "id=1; Domain=com"));
// assert(!store_cookie(*jar, "https://www.example.com/", "id=1; Domain=other.org"));
//
// assert(cookies_for(*jar, "https://api.example.com/").count == 1);
// assert(cookies_for(*jar, "https://example.org/").count == 0);
// ```
Cookie_Jar :: struct {
    cookies: [..] Jar_Cookie; // private
}

// Releases every cookie. The jar is empty afterwards and may be used again.
//
// ```jai,skip_on(wasm)
// jar: Cookie_Jar;
// stored := store_cookie(*jar, "https://example.com/", "a=1");
// free(*jar);
//
// assert(stored && cookies_for(*jar, "https://example.com/").count == 0);
// free(*jar);
// ```
free :: (jar: *Cookie_Jar) {
    for jar.cookies free_cookie(it);

    array_reset(*jar.cookies);

    jar.* = .{};
}

// What a `Set-Cookie` header of a response from `url` does to the jar. The client calls this for
// every response; call it yourself to prime a jar. Returns false for a cookie the rules refuse:
//
// - a malformed one, or one with control bytes or more than 4096 bytes of name and value;
// - a `Domain` that does not cover the host, or has one label and is not the host;
// - a `Secure` cookie from an insecure URL, or an insecure one that would shadow a secure one;
// - a `__Secure-` or `__Host-` name that breaks the rules of its prefix.
//
// A cookie whose `Max-Age` or `Expires` has passed removes the stored one and returns true.
//
// ```jai,skip_on(wasm)
// jar: Cookie_Jar;
// defer free(*jar);
//
// url := "https://example.com/";
// assert(store_cookie(*jar, url, "id=1; Secure; Path=/"));
// assert(cookies_for(*jar, url)[0].value == "1");
//
// assert(store_cookie(*jar, url, "id=; Max-Age=0; Path=/"));
// assert(cookies_for(*jar, url).count == 0);
// ```
store_cookie :: (jar: *Cookie_Jar, url: string, set_cookie: string) -> bool {
    parsed, problem := parse_url(url);

    if problem != .NONE return false;

    return store_for(jar, parsed, set_cookie);
}

// The cookies a request for `url` carries: longest path first, then oldest. The pairs are in
// temporary storage. Expired cookies are dropped.
//
// ```jai,skip_on(wasm)
// jar: Cookie_Jar;
// defer free(*jar);
//
// assert(store_cookie(*jar, "https://example.com/", "a=1; Path=/"));
// assert(store_cookie(*jar, "https://example.com/docs/x", "b=2")); // Path defaults to /docs
//
// pairs := cookies_for(*jar, "https://example.com/docs/y");
// assert(pairs.count == 2 && pairs[0].key == "b" && pairs[1].key == "a");
// assert(cookies_for(*jar, "https://example.com/").count == 1);
// ```
cookies_for :: (jar: *Cookie_Jar, url: string) -> [] Pair {
    parsed, problem := parse_url(url);

    if problem != .NONE return .[];

    return matching_cookies(jar, parsed);
}

#scope_module

MAX_COOKIES_PER_DOMAIN :: 50;
MAX_COOKIES_IN_JAR :: 3000;
MAX_ATTRIBUTE_BYTES :: 1024;
MAX_COOKIE_AGE :: 400 * 86400; // the cap browsers put on a cookie's life
SESSION_COOKIE :: 0x7fff_ffff_ffff_ffff;

Jar_Cookie :: struct {
    name: string;
    value: string;
    domain: string; // lowercase
    path: string;
    expires: s64; // seconds since 1970; SESSION_COOKIE: while the jar lives
    host_only: bool;
    secure: bool;
    allocator: Allocator; // of the four strings
}

// The `Cookie` header for a request to `url`, empty when no cookie applies.
jar_header :: (jar: *Cookie_Jar, url: Url) -> string {
    cookies := matching_cookies(jar, url);

    if cookies.count == 0 return "";

    builder: String_Builder;
    builder.allocator = temp;

    for cookies {
        if it_index append(*builder, "; ");

        print_to_builder(*builder, "%=%", it.key, it.value);
    }

    return builder_to_string(*builder,, temp);
}

// Stores what the response to `url` set.
jar_receive :: (jar: *Cookie_Jar, url: Url, headers: [] Header_Field) {
    for headers {
        if equal_nocase(it.name, "Set-Cookie") store_for(jar, url, it.value);
    }
}

#scope_file

free_cookie :: (cookie: Jar_Cookie) {
    free(cookie.name.data,, cookie.allocator);
    free(cookie.value.data,, cookie.allocator);
    free(cookie.domain.data,, cookie.allocator);
    free(cookie.path.data,, cookie.allocator);
}

remove_cookie_at :: (jar: *Cookie_Jar, index: int) {
    free_cookie(jar.cookies[index]);
    array_ordered_remove_by_index(*jar.cookies, index);
}

drop_expired :: (jar: *Cookie_Jar, now: s64) {
    i := jar.cookies.count - 1;

    while i >= 0 {
        if jar.cookies[i].expires <= now remove_cookie_at(jar, i);

        i -= 1;
    }
}

// An address has no subdomains. A last label of digits is treated as one too.
is_ip_host :: (url: Url) -> bool {
    if url.ipv6 return true;

    dot := find_index_from_right(url.host, #char ".");
    last := slice(url.host, dot + 1, url.host.count - dot - 1);

    if last.count == 0 return false;

    for last {
        if !is_digit(it) return false;
    }

    return true;
}

// HTTPS, or a loopback host, which browsers count as secure too.
secure_origin :: (url: Url) -> bool {
    return url.secure || equal_nocase(url.host, "localhost") || url.host == "127.0.0.1" || url.host == "::1";
}

// RFC 6265 5.1.3, for a name (not an address).
domain_covers :: (domain: string, host: string) -> bool {
    if host == domain return true;

    return host.count > domain.count && ends_with(host, domain) && host[host.count - domain.count - 1] == #char ".";
}

// RFC 6265 5.1.4.
path_covers :: (cookie_path: string, path: string) -> bool {
    if !begins_with(path, cookie_path) return false;
    if path.count == cookie_path.count return true;

    return cookie_path[cookie_path.count - 1] == #char "/" || path[cookie_path.count] == #char "/";
}

default_path :: (path: string) -> string {
    if path.count == 0 || path[0] != #char "/" return "/";

    slash := find_index_from_right(path, #char "/");

    return ifx slash <= 0 then "/" else slice(path, 0, slash);
}

matching_cookies :: (jar: *Cookie_Jar, url: Url) -> [] Pair {
    drop_expired(jar, unix_seconds_now());

    host := to_lower_copy(url.host,, temp);
    address := is_ip_host(url);
    secure := secure_origin(url);

    found: [..] Jar_Cookie;
    found.allocator = temp;

    for jar.cookies {
        if it.secure && !secure continue;

        if it.host_only || address {
            if host != it.domain continue;
        } else if !domain_covers(it.domain, host) continue;

        if !path_covers(it.path, url.path) continue;

        // Kept in creation order, so a stable insert puts longer paths first.
        at := found.count;

        while at > 0 && found[at - 1].path.count < it.path.count at -= 1;

        array_insert_at(*found, it, at);
    }

    pairs: [..] Pair;
    pairs.allocator = temp;

    for found array_add(*pairs, .{ copy_string(it.name,, temp), copy_string(it.value,, temp) });

    return pairs;
}

has_control_byte :: (text: string) -> bool {
    for text {
        if (it < 32 && it != #char "\t") || it == 127 return true;
    }

    return false;
}

store_for :: (jar: *Cookie_Jar, url: Url, set_cookie: string) -> bool {
    if has_control_byte(set_cookie) return false;

    rest := set_cookie;
    name, value, found := split_cookie_pair(take_attribute(*rest));

    if !found || name.count == 0 || name.count + value.count > MAX_COOKIE_BYTES return false;

    now := unix_seconds_now();
    host := to_lower_copy(url.host,, temp);
    domain: string;
    path: string;
    secure := false;
    expires: s64 = SESSION_COOKIE;
    from_max_age := false;

    while rest.count > 0 {
        attribute, argument, _ := split_cookie_pair(take_attribute(*rest));

        if argument.count > MAX_ATTRIBUTE_BYTES continue;

        if equal_nocase(attribute, "Secure") {
            secure = true;
        } else if equal_nocase(attribute, "Domain") {
            if argument.count == 0 continue;
            if argument[0] == #char "." argument = slice(argument, 1, argument.count - 1);

            domain = to_lower_copy(argument,, temp);
        } else if equal_nocase(attribute, "Path") {
            path = ifx argument.count && argument[0] == #char "/" then argument else "";
        } else if equal_nocase(attribute, "Max-Age") {
            seconds, ok := parse_max_age(argument);

            if ok {
                from_max_age = true;
                expires = ifx seconds <= 0 then 0 else now + min(seconds, MAX_COOKIE_AGE);
            }
        } else if equal_nocase(attribute, "Expires") && !from_max_age {
            date, ok := parse_cookie_date(argument);

            if ok expires = min(date, now + MAX_COOKIE_AGE);
        }
    }

    host_only := true;

    if domain.count {
        if is_ip_host(url) {
            if domain != host return false;
        } else if find_index_from_left(domain, #char ".") < 0 {
            // Without a public suffix list, one label may be a whole registry.
            if domain != host return false;
        } else {
            if domain[domain.count - 1] == #char "." || !domain_covers(domain, host) return false;

            host_only = false;
        }
    }

    if host_only domain = host;

    if !path.count path = default_path(url.path);

    secure_from := secure_origin(url);

    if secure && !secure_from return false;
    if has_prefix_nocase(name, "__Secure-") && !secure return false;

    if has_prefix_nocase(name, "__Host-") {
        if !secure || !host_only || path != "/" return false;
    }

    // An insecure origin must not replace or shadow a secure cookie.
    if !secure && !secure_from {
        for jar.cookies {
            if it.secure && it.name == name && (domain_covers(it.domain, domain) || domain_covers(domain, it.domain)) && path_covers(it.path, path) return false;
        }
    }

    drop_expired(jar, now);

    // A replaced cookie keeps its place, which is its age.
    place := -1;

    for jar.cookies {
        if it.name == name && it.domain == domain && it.path == path && it.host_only == host_only {
            place = it_index;

            break;
        }
    }

    if expires <= now {
        if place >= 0 remove_cookie_at(jar, place);

        return true;
    }

    if !jar.cookies.allocator.proc jar.cookies.allocator = context.allocator;

    allocator := jar.cookies.allocator;

    cookie: Jar_Cookie;
    cookie.name = copy_string(name,, allocator);
    cookie.value = copy_string(value,, allocator);
    cookie.domain = copy_string(domain,, allocator);
    cookie.path = copy_string(path,, allocator);
    cookie.expires = expires;
    cookie.host_only = host_only;
    cookie.secure = secure;
    cookie.allocator = allocator;

    if place >= 0 {
        free_cookie(jar.cookies[place]);
        jar.cookies[place] = cookie;

        return true;
    }

    count := 0;
    oldest := -1;

    for jar.cookies {
        if it.domain != domain continue;

        count += 1;

        if oldest < 0 oldest = it_index;
    }

    if count >= MAX_COOKIES_PER_DOMAIN remove_cookie_at(jar, oldest);
    else if jar.cookies.count >= MAX_COOKIES_IN_JAR remove_cookie_at(jar, 0);

    array_add(*jar.cookies, cookie);

    return true;
}

// `-`? digits. A huge number is capped rather than refused.
parse_max_age :: (text: string) -> s64, bool {
    negative := text.count && text[0] == #char "-";
    digits := ifx negative then slice(text, 1, text.count - 1) else text;

    if !digits.count return 0, false;

    value: s64;

    for digits {
        if !is_digit(it) return 0, false;

        if value <= MAX_COOKIE_AGE value = value * 10 + (it - #char "0");
    }

    return ifx negative then -value else value, true;
}

// The lenient date of RFC 6265 5.1.1, as seconds since 1970.
parse_cookie_date :: (text: string) -> s64, bool {
    delimiter :: (c: u8) -> bool {
        return c == 9 || (c >= 0x20 && c <= 0x2F) || (c >= 0x3B && c <= 0x40) || (c >= 0x5B && c <= 0x60) || (c >= 0x7B && c <= 0x7E);
    }

    // Leading digits of `token`: their value and how many (at most `limit`, else none).
    digits :: (token: string, at: *int, limit: int) -> int, bool {
        value := 0;
        start := at.*;

        while at.* < token.count && is_digit(token[at.*]) {
            if at.* - start >= limit return 0, false;

            value = value * 10 + (token[at.*] - #char "0");
            at.* += 1;
        }

        return value, at.* > start;
    }

    hour, minute, second, day, month, year: int;
    has_time, has_day, has_month, has_year: bool;

    position := 0;

    while position < text.count {
        while position < text.count && delimiter(text[position]) position += 1;

        start := position;

        while position < text.count && !delimiter(text[position]) && text[position] != #char ":" position += 1;

        // `:` belongs to the token: it is not a delimiter.
        while position < text.count && !delimiter(text[position]) position += 1;

        token := slice(text, start, position - start);

        if !token.count continue;

        if !has_time {
            at := 0;
            h, ok1 := digits(token, *at, 2);

            if ok1 && at < token.count && token[at] == #char ":" {
                at += 1;
                m, ok2 := digits(token, *at, 2);

                if ok2 && at < token.count && token[at] == #char ":" {
                    at += 1;
                    s, ok3 := digits(token, *at, 2);

                    if ok3 {
                        hour, minute, second = h, m, s;
                        has_time = true;

                        continue;
                    }
                }
            }
        }

        if !has_day {
            at := 0;
            value, ok := digits(token, *at, 2);

            if ok {
                day = value;
                has_day = true;

                continue;
            }
        }

        if !has_month && token.count >= 3 {
            for MONTH_NAMES {
                if equal_nocase(slice(token, 0, 3), it) {
                    month = it_index + 1;
                    has_month = true;
                }
            }

            if has_month continue;
        }

        if !has_year {
            at := 0;
            value, ok := digits(token, *at, 4);

            if ok && at >= 2 {
                year = value;
                has_year = true;
            }
        }
    }

    if !has_time || !has_day || !has_month || !has_year return 0, false;

    if year >= 70 && year <= 99 year += 1900;
    else if year < 70 year += 2000;

    if day < 1 || day > 31 || year < 1601 || hour > MAX_HOUR || minute > MAX_MINUTE || second > 59 return 0, false;

    return days_from_civil(year, month, day) * SECONDS_PER_DAY + hour * SECONDS_PER_HOUR + minute * 60 + second, true;
}
