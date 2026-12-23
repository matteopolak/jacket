// Binding names written by hand beside the generated declarations, which use them: types with members of newer Windows
// SDKs that MinGW-w64's headers lack or give another name, such as the flags of an `addrinfo`.

AI :: enum_flags s32 {
    PASSIVE :: 0x00000001;
    CANONNAME :: 0x00000002;
    NUMERICHOST :: 0x00000004;
    NUMERICSERV :: 0x00000008;
    DNS_ONLY :: 0x00000010;
    FORCE_CLEAR_TEXT :: 0x00000020;
    BYPASS_DNS_CACHE :: 0x00000040;
    RETURN_TTL :: 0x00000080;
    ALL :: 0x00000100;
    ADDRCONFIG :: 0x00000400;
    V4MAPPED :: 0x00000800;
    NON_AUTHORITATIVE :: 0x00004000;
    SECURE :: 0x00008000;
    RETURN_PREFERRED_NAMES :: 0x00010000;
    FQDN :: 0x00020000;
    FILESERVER :: 0x00040000;
    DISABLE_IDN_ENCODING :: 0x00080000;
    SECURE_WITH_FALLBACK :: 0x00100000;
    EXCLUSIVE_CUSTOM_SERVERS :: 0x00200000;
    RETURN_RESPONSE_FLAGS :: 0x10000000;
    REQUIRE_SECURE :: 0x20000000;
    RESOLUTION_HANDLE :: 0x40000000;
    EXTENDED :: 0x80000000;
    DNS_SERVER_TYPE_UDP :: 0x1;
    DNS_SERVER_TYPE_DOH :: 0x2;
    DNS_SERVER_TYPE_DOT :: 0x3;
    DNS_SERVER_UDP_FALLBACK :: 0x1;
    DNS_RESPONSE_SECURE :: 0x1;
    DNS_RESPONSE_HOSTFILE :: 0x2;
    EXTRA_DNSSEC_REQUIRED :: 0x0000000000000001;

    AI_PASSIVE :: PASSIVE;
    AI_CANONNAME :: CANONNAME;
    AI_NUMERICHOST :: NUMERICHOST;
    AI_NUMERICSERV :: NUMERICSERV;
    AI_DNS_ONLY :: DNS_ONLY;
    AI_FORCE_CLEAR_TEXT :: FORCE_CLEAR_TEXT;
    AI_BYPASS_DNS_CACHE :: BYPASS_DNS_CACHE;
    AI_RETURN_TTL :: RETURN_TTL;
    AI_ALL :: ALL;
    AI_ADDRCONFIG :: ADDRCONFIG;
    AI_V4MAPPED :: V4MAPPED;
    AI_NON_AUTHORITATIVE :: NON_AUTHORITATIVE;
    AI_SECURE :: SECURE;
    AI_RETURN_PREFERRED_NAMES :: RETURN_PREFERRED_NAMES;
    AI_FQDN :: FQDN;
    AI_FILESERVER :: FILESERVER;
    AI_DISABLE_IDN_ENCODING :: DISABLE_IDN_ENCODING;
    AI_SECURE_WITH_FALLBACK :: SECURE_WITH_FALLBACK;
    AI_EXCLUSIVE_CUSTOM_SERVERS :: EXCLUSIVE_CUSTOM_SERVERS;
    AI_RETURN_RESPONSE_FLAGS :: RETURN_RESPONSE_FLAGS;
    AI_REQUIRE_SECURE :: REQUIRE_SECURE;
    AI_RESOLUTION_HANDLE :: RESOLUTION_HANDLE;
    AI_EXTENDED :: EXTENDED;
    AI_DNS_SERVER_TYPE_UDP :: DNS_SERVER_TYPE_UDP;
    AI_DNS_SERVER_TYPE_DOH :: DNS_SERVER_TYPE_DOH;
    AI_DNS_SERVER_TYPE_DOT :: DNS_SERVER_TYPE_DOT;
    AI_DNS_SERVER_UDP_FALLBACK :: DNS_SERVER_UDP_FALLBACK;
    AI_DNS_RESPONSE_SECURE :: DNS_RESPONSE_SECURE;
    AI_DNS_RESPONSE_HOSTFILE :: DNS_RESPONSE_HOSTFILE;
    AI_EXTRA_DNSSEC_REQUIRED :: EXTRA_DNSSEC_REQUIRED;
}

IPPROTO :: enum s32 {
    HOPOPTS :: 0;
    ICMP :: 1;
    IGMP :: 2;
    GGP :: 3;
    IPV4 :: 4;
    ST :: 5;
    TCP :: 6;
    CBT :: 7;
    EGP :: 8;
    IGP :: 9;
    PUP :: 12;
    UDP :: 17;
    IDP :: 22;
    RDP :: 27;
    IPV6 :: 41;
    ROUTING :: 43;
    FRAGMENT :: 44;
    ESP :: 50;
    AH :: 51;
    ICMPV6 :: 58;
    NONE :: 59;
    DSTOPTS :: 60;
    ND :: 77;
    ICLFXBM :: 78;
    PIM :: 103;
    PGM :: 113;
    L2TP :: 115;
    SCTP :: 132;
    RAW :: 255;
    MAX :: 256;
    RESERVED_RAW :: 257;
    RESERVED_IPSEC :: 258;
    RESERVED_IPSECOFFLOAD :: 259;
    RESERVED_WNV :: 260;
    RESERVED_MAX :: 261;

    IPPROTO_HOPOPTS :: HOPOPTS;
    IPPROTO_ICMP :: ICMP;
    IPPROTO_IGMP :: IGMP;
    IPPROTO_GGP :: GGP;
    IPPROTO_IPV4 :: IPV4;
    IPPROTO_ST :: ST;
    IPPROTO_TCP :: TCP;
    IPPROTO_CBT :: CBT;
    IPPROTO_EGP :: EGP;
    IPPROTO_IGP :: IGP;
    IPPROTO_PUP :: PUP;
    IPPROTO_UDP :: UDP;
    IPPROTO_IDP :: IDP;
    IPPROTO_RDP :: RDP;
    IPPROTO_IPV6 :: IPV6;
    IPPROTO_ROUTING :: ROUTING;
    IPPROTO_FRAGMENT :: FRAGMENT;
    IPPROTO_ESP :: ESP;
    IPPROTO_AH :: AH;
    IPPROTO_ICMPV6 :: ICMPV6;
    IPPROTO_NONE :: NONE;
    IPPROTO_DSTOPTS :: DSTOPTS;
    IPPROTO_ND :: ND;
    IPPROTO_ICLFXBM :: ICLFXBM;
    IPPROTO_PIM :: PIM;
    IPPROTO_PGM :: PGM;
    IPPROTO_L2TP :: L2TP;
    IPPROTO_SCTP :: SCTP;
    IPPROTO_RAW :: RAW;
    IPPROTO_MAX :: MAX;
    IPPROTO_RESERVED_RAW :: RESERVED_RAW;
    IPPROTO_RESERVED_IPSEC :: RESERVED_IPSEC;
    IPPROTO_RESERVED_IPSECOFFLOAD :: RESERVED_IPSECOFFLOAD;
    IPPROTO_RESERVED_WNV :: RESERVED_WNV;
    IPPROTO_RESERVED_MAX :: RESERVED_MAX;
}

MSG :: enum_flags s32 {
    TRUNC :: 0x0100;
    CTRUNC :: 0x0200;
    BCAST :: 0x0400;
    MCAST :: 0x0800;
    ERRQUEUE :: 0x1000;
    OOB :: 0x1;
    PEEK :: 0x2;
    DONTROUTE :: 0x4;
    WAITALL :: 0x8;
    PUSH_IMMEDIATE :: 0x20;
    PARTIAL :: 0x8000;
    INTERRUPT :: 0x10;
    MAXIOVLEN :: 16;

    MSG_TRUNC :: TRUNC;
    MSG_CTRUNC :: CTRUNC;
    MSG_BCAST :: BCAST;
    MSG_MCAST :: MCAST;
    MSG_ERRQUEUE :: ERRQUEUE;
    MSG_OOB :: OOB;
    MSG_PEEK :: PEEK;
    MSG_DONTROUTE :: DONTROUTE;
    MSG_WAITALL :: WAITALL;
    MSG_PUSH_IMMEDIATE :: PUSH_IMMEDIATE;
    MSG_PARTIAL :: PARTIAL;
    MSG_INTERRUPT :: INTERRUPT;
    MSG_MAXIOVLEN :: MAXIOVLEN;
}

SCOPE_ID :: struct {
    struct {
        using anon_struct: struct {
            __bitfield: u32;

        };

        #overlay (anon_struct) Value: u32;
    }
}

SCOPE_LEVEL :: enum s32 {
    Interface :: 1;
    Link :: 2;
    Subnet :: 3;
    Admin :: 4;
    Site :: 5;
    Organization :: 8;
    Global :: 14;
    Count :: 16;

    ScopeLevelInterface :: Interface;
    ScopeLevelLink :: Link;
    ScopeLevelSubnet :: Subnet;
    ScopeLevelAdmin :: Admin;
    ScopeLevelSite :: Site;
    ScopeLevelOrganization :: Organization;
    ScopeLevelGlobal :: Global;
    ScopeLevelCount :: Count;
}

SOCKET_PRIORITY_HINT :: enum s32 {
    PriorityHintVeryLow :: 0;
    PriorityHintLow :: 1;
    PriorityHintNormal :: 2;
    MaximumPriorityHintType :: 3;

    SocketPriorityHintVeryLow :: PriorityHintVeryLow;
    SocketPriorityHintLow :: PriorityHintLow;
    SocketPriorityHintNormal :: PriorityHintNormal;
    SocketMaximumPriorityHintType :: MaximumPriorityHintType;
}

WSAEcomparator :: enum s32 {
    EQUAL :: 0;
    NOTLESS :: 1;

    COMP_EQUAL :: EQUAL;
    COMP_NOTLESS :: NOTLESS;
}

INET_PORT_RESERVATION_INSTANCE :: struct {
    Reservation: INET_PORT_RESERVATION;
    Token: INET_PORT_RESERVATION_TOKEN;
}

// The header's tag names, which its other declarations spell.
_SCOPE_ID :: SCOPE_ID;
_SCOPE_LEVEL :: SCOPE_LEVEL;
_WSAEcomparator :: WSAEcomparator;
