// Who to trust on Windows: the operating system. The root store is not read (a root the system
// would fetch on demand through Windows Update is not in it yet), so the connection is made with
// mbedTLS's own check off, and after the handshake the server's chain goes to CryptoAPI: build the
// chain with `CertGetCertificateChain` and check it with `CertVerifyCertificateChainPolicy` and
// the SSL policy for the server name. This is what Go does too. Revocation is not checked.
//
// Windows may download missing intermediates or roots while it builds the chain, so this can block
// the scheduler thread for a moment (there is no way to run it asynchronously).

Crypto :: #import "internal/bindings/windows-api/crypto";

// Asks CryptoAPI whether `chain` (DER, the server's certificate first) is a valid chain for
// `server_name`. "" if it is, else why not.
system_verify :: (chain: [][] u8, server_name: string, data: *void) -> string {
    store := Crypto.CertOpenStore(Crypto.CERT_STORE_PROV_MEMORY, 0, 0, 0, null);

    if !store return "CertOpenStore failed";

    defer Crypto.CertCloseStore(store, 0);

    leaf: Crypto.PCCERT_CONTEXT;

    defer if leaf Crypto.CertFreeCertificateContext(leaf);

    // Every certificate the server sent goes in the store, so the intermediates are found.
    for der, index: chain {
        certificate := Crypto.CertCreateCertificateContext(Crypto.X509_ASN_ENCODING, der.data, cast(u32) der.count);

        if !certificate return "the server sent a certificate Windows cannot read";

        if index == 0 {
            leaf = certificate;
        } else {
            Crypto.CertAddCertificateContextToStore(store, certificate, Crypto.CERT_STORE_ADD_ALWAYS, null);
            Crypto.CertFreeCertificateContext(certificate);
        }
    }

    // The server's identity, as the TLS server authentication usage.
    usages: [1] *u8;

    usages[0] = temp_c_string(Crypto.szOID_PKIX_KP_SERVER_AUTH);

    parameters: Crypto.CERT_CHAIN_PARA;

    parameters.cbSize = size_of(Crypto.CERT_CHAIN_PARA);
    parameters.RequestedUsage.dwType = Crypto.USAGE_MATCH_TYPE_AND;
    parameters.RequestedUsage.Usage.cUsageIdentifier = 1;
    parameters.RequestedUsage.Usage.rgpszUsageIdentifier = usages.data;

    chain_context: Crypto.PCCERT_CHAIN_CONTEXT;

    if Crypto.CertGetCertificateChain(null, leaf, null, store, *parameters, Crypto.CERT_CHAIN_CACHE_END_CERT, null, *chain_context) == 0 {
        return "Windows could not build a certificate chain";
    }

    defer Crypto.CertFreeCertificateChain(chain_context);

    // The name is UTF-16 and ends in a zero. Host names are ASCII (internationalised ones arrive
    // as punycode).
    // Preserve temporary-storage ownership through Basic's public scratch API. The
    // buffer is only borrowed by the synchronous policy check below.
    if server_name.count < 0 || server_name.count > 0x7fffffffffffffff / size_of(u16) - 1 {
        return "the TLS server name is too long";
    }

    name := cast(*u16) talloc((server_name.count + 1) * size_of(u16));

    if !name return "could not allocate the TLS server name";

    for 0..server_name.count - 1 name[it] = server_name[it];

    name[server_name.count] = 0;

    https: Crypto.HTTPSPolicyCallbackData;

    https.cbSize = size_of(Crypto.HTTPSPolicyCallbackData);
    https.dwAuthType = Crypto.AUTHTYPE_SERVER;
    https.pwszServerName = ifx server_name.count > 0 then name else null;

    policy: Crypto.CERT_CHAIN_POLICY_PARA;

    policy.cbSize = size_of(Crypto.CERT_CHAIN_POLICY_PARA);
    policy.pvExtraPolicyPara = *https;

    status: Crypto.CERT_CHAIN_POLICY_STATUS;

    status.cbSize = size_of(Crypto.CERT_CHAIN_POLICY_STATUS);

    if Crypto.CertVerifyCertificateChainPolicy(Crypto.CERT_CHAIN_POLICY_SSL, chain_context, *policy, *status) == 0 {
        return "Windows could not check the certificate chain";
    }

    if status.dwError == 0 return "";

    return windows_verify_message(status.dwError);
}

// Why CryptoAPI refused a chain, in words, from the error code its SSL policy check reports.
windows_verify_message :: (code: u32) -> string {
    if code == {
        case 0x800B0101; return "the certificate has expired or is not yet valid";
        case 0x800B0109; return "the certificate chain ends in a root that is not trusted";
        case 0x800B010A; return "the certificate chain could not be built to a trusted root";
        case 0x800B010F; return "the certificate is not valid for the server name";
        case 0x800B0110; return "the certificate is not for server authentication";
        case 0x800B0106; return "the certificate is not for server authentication";
        case 0x800B010C; return "the certificate has been revoked";
        case 0x80092010; return "the certificate has been revoked";
        case 0x80096004; return "the certificate's signature is not valid";
    }

    return tprint("Windows rejected the certificate chain (0x%)", FormatInt.{ value = code, base = 16 });
}
