/* What tools/native_libs/mbedtls/jai_mbedtls.c exports to stdlib/Extensions/Tls: the library's objects
 * allocated and freed on the C side, one start of the library, the system's root certificates and
 * the few reads of the library's private structures. stdlib/internal/bindings/mbedtls is generated
 * from this header and the library's own headers (tools/bindings/generator/generate.py). */
#ifndef JAI_MBEDTLS_H
#define JAI_MBEDTLS_H

#include <stddef.h>

#include "mbedtls/ssl.h"
#include "mbedtls/x509_crt.h"
#include "mbedtls/x509_crl.h"
#include "mbedtls/pk.h"

/* Starts mbedTLS (and PSA, which TLS 1.3 needs). Safe from any thread, any number of times: 0 once
 * it is ready, the PSA status otherwise. */
int jai_tls_init(void);

/* The random generator every connection and key parse uses: PSA's, which is locked inside. */
int jai_tls_random(void *state, unsigned char *output, size_t length);

/* A connection, zeroed and initialised, or NULL; `jai_tls_ssl_free` releases it. */
mbedtls_ssl_context *jai_tls_ssl_new(void);
void jai_tls_ssl_free(mbedtls_ssl_context *ssl);

/* Each connection's own pointer (the Jai side's stream), which the library's callbacks hand back. */
void jai_tls_ssl_set_user(mbedtls_ssl_context *ssl, void *user);
void *jai_tls_ssl_user(mbedtls_ssl_context *ssl);

/* A configuration for a client or a server with the library's defaults, the shared random
 * generator and the protocol versions. NULL with the library's
 * error in `status` when it cannot be made. */
mbedtls_ssl_config *jai_tls_conf_new(int is_client, mbedtls_ssl_protocol_version min_version, mbedtls_ssl_protocol_version max_version, int *status);
void jai_tls_conf_free(mbedtls_ssl_config *conf);

/* A client's trust: `roots` and `crl` (either may be NULL) are checked as the library does, and
 * `ignore_name` drops its host name check (the name is still sent as SNI), `anchored` demands that
 * the chain ends in a self-signed certificate of `roots`. If `crl` is given, the leaf's issuer must
 * have a list in it. */
void jai_tls_conf_verify(mbedtls_ssl_config *conf, const mbedtls_x509_crt *roots, const mbedtls_x509_crl *crl, int ignore_name, int anchored);

/* The alert description (RFC 8446, 6) the peer's fatal alert carried, or -1. */
int jai_tls_ssl_alert(mbedtls_ssl_context *ssl);

/* A certificate chain, zeroed and initialised, or NULL; `jai_tls_crt_free` releases it. */
mbedtls_x509_crt *jai_tls_crt_new(void);
void jai_tls_crt_free(mbedtls_x509_crt *crt);

/* Adds the certificates in `data` (PEM, any number, or one DER) to `crt`: 0 when every one parsed, else a
 * negative error (nothing parsed and the first failure) or the count of certificates that did not. */
int jai_tls_crt_parse(mbedtls_x509_crt *crt, const unsigned char *data, size_t length);

/* The DER of a certificate and the next one of a chain (NULL at the end). */
const unsigned char *jai_tls_crt_der(const mbedtls_x509_crt *crt, size_t *length);
const mbedtls_x509_crt *jai_tls_crt_next(const mbedtls_x509_crt *crt);

/* A revocation list, zeroed and initialised, or NULL; `jai_tls_crl_free` releases it. */
mbedtls_x509_crl *jai_tls_crl_new(void);
void jai_tls_crl_free(mbedtls_x509_crl *crl);

/* Adds the lists in `data` (PEM, any number, or one DER) to `crl`: 0, or the library's error. */
int jai_tls_crl_parse(mbedtls_x509_crl *crl, const unsigned char *data, size_t length);

/* A private key context, zeroed and initialised, or NULL; `jai_tls_pk_free` releases it. */
mbedtls_pk_context *jai_tls_pk_new(void);
void jai_tls_pk_free(mbedtls_pk_context *pk);

/* A private key in PEM or DER, with the password it is encrypted with (NULL for none). */
int jai_tls_pk_parse(mbedtls_pk_context *pk, const unsigned char *data, size_t length, const unsigned char *password, size_t password_length);

/* The parsed system root certificates, loaded on first use and shared (read-only) afterwards; NULL when
 * the system has none or the operating system's own verifier is used (macOS and Windows). */
const mbedtls_x509_crt *jai_tls_system_roots(void);

#endif
