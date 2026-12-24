#scope_module

// SHA-256 of `text`.
sha256 :: (text: string) -> [32] u8 {
    return Digest.digest(.SHA256, text).bytes;
}

// HMAC-SHA-256 of `message` under `key`.
hmac_sha256 :: (key: string, message: string) -> [32] u8 {
    return Digest.hmac(.SHA256, key, message).bytes;
}

// PBKDF2-HMAC-SHA-256 with a 32-byte result; all zeros when `iterations` is below 1.
pbkdf2_sha256 :: (password: string, salt: string, iterations: s64) -> [32] u8 {
    key: [32] u8;

    Digest.pbkdf2_hmac(.SHA256, password, salt, iterations, key);

    return key;
}
// SCRAM-SHA-256 and SCRAM-SHA-256-PLUS (RFC 5802, RFC 7677, RFC 5929 tls-server-end-point).

// The client side of one SCRAM exchange: what it sent and the signature it expects back.
Scram :: struct {
    started: bool; // the client's first message is sent
    proof_sent: bool; // the client's final message is sent: `server_signature` is known
    verified: bool; // the server proved it knows the password
    plus: bool; // channel binding is in use
    nonce: string;
    client_first_bare: string;
    binding: string; // the gs2 header, then the certificate hash for -PLUS
    server_signature: [32] u8;
}

// Frees what a SCRAM exchange holds.
//
// - s: the exchange state to release; it is reset.
free_scram :: (s: *Scram) {
    free(s.nonce);
    free(s.client_first_bare);
    free(s.binding);
    s.* = .{};
}

// Picks a mechanism from the server's offer and sends the client-first message.
//
// - c: the connection to answer on.
// - config: the connection settings; `channel_binding` decides whether -PLUS is used.
// - s: the exchange state, filled in for the later steps.
// - mechanisms: the SASL mechanism names the server offered.
scram_start :: (c: *Connection, config: Config, s: *Scram, mechanisms: [] string) -> Pg_Error {
    if s.started return protocol_error(c, "a second SASL start");

    offers_plain := array_find(mechanisms, "SCRAM-SHA-256");
    offers_plus := array_find(mechanisms, "SCRAM-SHA-256-PLUS");

    certificate_hash: string;

    #if TLS {
        if c.tls_used && offers_plus && config.channel_binding != .DISABLE {
            certificate_hash = tls_server_end_point(c.tls);
        }
    }

    s.plus = certificate_hash.count > 0;
    if config.channel_binding == .REQUIRE && !s.plus {
        if !c.tls_used return auth_error(c, "channel binding required, but SSL not in use");
        if !offers_plus return auth_error(c, "channel binding is required, but server did not offer an authentication method that supports channel binding");
        return auth_error(c, "channel binding required, but the server certificate's signature has no hash to bind to");
    }

    if !s.plus && !offers_plain {
        return auth_error(c, tprint("the server offers no SASL mechanism this client supports: %", mechanisms));
    }

    // "y": the client could bind but the server did not offer it, which lets the server notice a
    // downgrade. "n": the client is not binding at all.
    header: string;
    if s.plus header = "p=tls-server-end-point,,";
    else if c.tls_used && !offers_plus && config.channel_binding != .DISABLE header = "y,,";
    else header = "n,,";

    s.binding = join(header, certificate_hash);

    random: [18] u8;
    if !Random.random_bytes(random) return auth_error(c, "the system's random number generator failed");

    s.nonce = Base64.base64_encode(cast(string) random);
    s.client_first_bare = join("n=,r=", s.nonce);
    s.started = true;

    mechanism := ifx s.plus then "SCRAM-SHA-256-PLUS" else "SCRAM-SHA-256";
    first := join(header, s.client_first_bare,, temp);

    begin_message(c, #char "p");
    put_cstring(*c.out, mechanism);
    put_u32(*c.out, cast(u32) first.count);
    put_bytes(*c.out, first);
    end_message(c);

    return send(c);
}

// Answers the server-first message with the client-final message.
//
// - c: the connection to answer on.
// - config: the connection settings: `password` and `max_scram_iterations` matter here.
// - s: the exchange state from `scram_start`.
// - data: the server-first message.
scram_continue :: (c: *Connection, config: Config, s: *Scram, data: [] u8) -> Pg_Error {
    if !s.started || s.proof_sent return protocol_error(c, "a SASL continuation out of order");

    server_first := cast(string) data;
    server_nonce, salt_text, iteration_text: string;
    rest := server_first;

    while rest {
        found, item, after := split_from_left(rest, #char ",");
        if !found {
            item = rest;
            after = "";
        }

        rest = after;
        if begins_with(item, "r=") server_nonce = advance(item, 2);
        else if begins_with(item, "s=") salt_text = advance(item, 2);
        else if begins_with(item, "i=") iteration_text = advance(item, 2);
        else if begins_with(item, "m=") return auth_error(c, "the server asked for a SCRAM extension this client does not know");
    }

    if !begins_with(server_nonce, s.nonce) || server_nonce.count <= s.nonce.count {
        return auth_error(c, "the server's SCRAM nonce does not extend the client's");
    }

    salt, decoded := Base64.base64_decode(salt_text);

    defer free(salt);
    if !decoded || !salt return protocol_error(c, "a bad SCRAM salt");

    iterations, valid, extra := string_to_int(iteration_text);
    if !valid || extra || iterations < 1 return protocol_error(c, "a bad SCRAM iteration count");

    if iterations > config.max_scram_iterations {
        return auth_error(c, tprint("the server asked for % SCRAM iterations, more than max_scram_iterations (%)", iterations, config.max_scram_iterations));
    }

    final: string;
    final, s.server_signature = scram_client_proof(config.password, s.client_first_bare, s.binding, server_first, server_nonce, salt, iterations);
    s.proof_sent = true;

    begin_message(c, #char "p");
    put_bytes(*c.out, final);
    end_message(c);

    return send(c);
}

// SaltedPassword (the PBKDF2 of the password) for the last few (password, salt, iterations)
// triples of the process, so a pool that reconnects, or opens several connections at once, runs
// the iterations once. The key is a hash of the triple: the cache holds no password text. The
// salted value is as good as the password for logging in with SCRAM, and lives as long as the
// process, as the password does in the connection's `Config`.
SALTED_CACHE_SIZE :: 16;

// One cached salted password, keyed by a hash of the password, salt and iteration count.
Salted_Entry :: struct {
    key: [32] u8;
    salted: [32] u8;
    used: s64;
    full: bool;
}

salted_cache: [SALTED_CACHE_SIZE] Salted_Entry;
salted_tick: s64;
salted_lock: s32; // 0 free, 1 taken: connections open on any thread
salted_runs: s64; // how many times PBKDF2 ran, for the tests

// Takes the lock of the salted-password cache, spinning until it is free.
lock_salted :: () {
    while !compare_and_swap(*salted_lock, cast(s32) 0, cast(s32) 1) sleep_milliseconds(0);
}

// Releases the lock of the salted-password cache.
unlock_salted :: () {
    atomic_store(*salted_lock, cast(s32) 0);
}

// PBKDF2 of the password, taken from the cache when it was computed before.
//
// - password: the password, already prepared.
// - salt: the decoded salt from the server.
// - iterations: the PBKDF2 iteration count from the server.
salted_password :: (password: string, salt: string, iterations: s64) -> [32] u8 {
    key := sha256(tprint("%:%:%:%", password.count, password, iterations, Base64.base64_encode(salt,, temp)));

    lock_salted();

    for *salted_cache {
        if it.full && memcmp(it.key.data, key.data, 32) == 0 {
            salted_tick += 1;
            it.used = salted_tick;
            found := it.salted;

            unlock_salted();

            return found;
        }
    }

    unlock_salted();

    salted := pbkdf2_sha256(password, salt, iterations);

    lock_salted();

    slot := *salted_cache[0];

    for *salted_cache {
        if !it.full {
            slot = it;
            break;
        }

        if it.used < slot.used slot = it;
    }

    salted_tick += 1;
    salted_runs += 1;
    slot.* = .{ key = key, salted = salted, used = salted_tick, full = true };
    unlock_salted();

    return salted;
}

// Checks the server-final message: its signature proves the server knows the password.
//
// - c: the connection the exchange runs on.
// - s: the exchange state, marked verified when the signature is right.
// - data: the server-final message.
scram_finish :: (c: *Connection, s: *Scram, data: [] u8) -> Pg_Error {
    if !s.proof_sent || s.verified return protocol_error(c, "a SASL final message out of order");

    text := cast(string) data;
    if begins_with(text, "e=") return auth_error(c, tprint("the server rejected SCRAM: %", advance(text, 2)));
    if !begins_with(text, "v=") return protocol_error(c, "a bad SCRAM final message");

    end := find_index_from_left(text, #char ",");
    encoded := ifx end < 0 then advance(text, 2) else slice(text, 2, end - 2);
    signature, decoded := Base64.base64_decode(encoded);

    defer free(signature);
    if !decoded || signature.count != 32 return auth_error(c, "the server's SCRAM signature is malformed");

    difference: u8;
    for 0..31 difference |= signature[it] ^ s.server_signature[it];
    if difference return auth_error(c, "the server's SCRAM signature is wrong: it does not know the password");

    s.verified = true;

    return .{};
}

// The password as SCRAM uses it: SASLprep (saslprep.jai), or its own bytes when that cannot be
// done, like libpq.
//
// - password: the password as the user gave it.
prepare_password :: (password: string) -> string {
    prepared, _ := saslprep(password);
    return prepared;
}

#if TLS {
    // The hash of the server's certificate for tls-server-end-point: the certificate's own
    // signature hash, with MD5 and SHA-1 raised to SHA-256. Empty when the signature uses no hash
    // (Ed25519) or one this client cannot compute.
    //
    // - stream: the TLS stream whose peer certificate is hashed.
    tls_server_end_point :: (stream: *Tls.Tls_Stream) -> string {
        text := cast(string) Tls.peer_certificate_der(stream);
        if !text return "";

        hash := Tls.peer_certificate_signature_hash(stream);
        if hash == "md5" || hash == "sha1" || hash == "sha256" {
            digest := Digest.digest(.SHA256, text);
            return copy_string(string.{ digest.bytes.count, digest.bytes.data },, temp);
        } else if hash == "sha384" {
            digest := Digest.digest(.SHA384, text);
            return copy_string(string.{ digest.bytes.count, digest.bytes.data },, temp);
        } else if hash == "sha512" {
            digest := Digest.digest(.SHA512, text);
            return copy_string(string.{ digest.bytes.count, digest.bytes.data },, temp);
        }

        return "";
    }
}

#scope_export

// The SCRAM-SHA-256 secret the server stores for a password, to put in `ALTER ROLE ... PASSWORD`
// without the server seeing the password (libpq's PQencryptPasswordConn does the same). The
// password is prepared with SASLprep. `iterations` is what the server reports as
// `scram_iterations`, 4096 by default.
//
// - password: the plain password.
// - iterations: how many rounds of hashing to apply.
scram_secret :: (password: string, iterations := 4096) -> string {
    salt: [16] u8;

    Random.random_bytes(salt);

    salted := pbkdf2_sha256(prepare_password(password), string.{ salt.count, salt.data }, iterations);
    salted_text := string.{ 32, salted.data };
    client_key := hmac_sha256(salted_text, "Client Key");
    stored_key := sha256(string.{ 32, client_key.data });
    server_key := hmac_sha256(salted_text, "Server Key");

    return tprint("SCRAM-SHA-256$%:%$%:%", iterations, Base64.base64_encode(string.{ salt.count, salt.data },, temp), Base64.base64_encode(string.{ 32, stored_key.data },, temp), Base64.base64_encode(string.{ 32, server_key.data },, temp));
}

// The client-final-message for a server-first-message, and the signature the server must prove it
// knows in its final message. `binding` is the GS2 header (plus the certificate hash for -PLUS),
// `salt` the decoded salt. Exported so the RFC 7677 example can be checked.
//
// - password: the plain password.
// - client_first_bare: the client-first message without its GS2 header.
// - binding: the GS2 header, plus the certificate hash for -PLUS.
// - server_first: the server-first message, as received.
// - server_nonce: the `r=` value of the server-first message.
// - salt: the decoded `s=` value.
// - iterations: the `i=` value.
scram_client_proof :: (password: string, client_first_bare: string, binding: string, server_first: string, server_nonce: string, salt: string, iterations: s64) -> final: string, server_signature: [32] u8 {
    salted := salted_password(prepare_password(password), salt, iterations);
    salted_text := string.{ 32, salted.data };
    client_key := hmac_sha256(salted_text, "Client Key");
    stored_key := sha256(string.{ 32, client_key.data });

    encoded_binding := Base64.base64_encode(binding,, temp);
    without_proof := tprint("c=%,r=%", encoded_binding, server_nonce);
    auth_message := tprint("%,%,%", client_first_bare, server_first, without_proof);
    client_signature := hmac_sha256(string.{ 32, stored_key.data }, auth_message);
    proof: [32] u8;

    for 0..31 proof[it] = client_key[it] ^ client_signature[it];

    server_key := hmac_sha256(salted_text, "Server Key");
    signature := hmac_sha256(string.{ 32, server_key.data }, auth_message);
    final := tprint("%,p=%", without_proof, Base64.base64_encode(string.{ 32, proof.data },, temp));

    return final, signature;
}

// How many times a SCRAM exchange ran PBKDF2 in this process: cache hits do not count.
scram_pbkdf2_runs :: () -> s64 {
    lock_salted();
    runs := salted_runs;
    unlock_salted();

    return runs;
}

// The MD5 secret for a password and a role name: `md5` and the hash of the two joined.
//
// - password: the plain password.
// - user: the role name.
md5_secret :: (password: string, user: string) -> string {
    return tprint("md5%", md5_text(join(password, user,, temp)));
}

#scope_module

// The MD5 of `text` as 32 lowercase hex characters, in temporary storage.
md5_text :: (text: string) -> string {
    return Digest.to_hex(Digest.digest(.MD5, text));
}
