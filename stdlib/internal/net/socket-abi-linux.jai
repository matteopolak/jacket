// Native socket declarations for linux.
#scope_file
#import "internal/bindings/posix-api";

// Unix select takes the native timeval through a private spelling.
TIMEVAL :: timeval;
libc :: #system_library "libc"; @native(external)
#scope_export

addrinfo :: struct {
    ai_flags: AI;
    ai_family: s32;
    ai_socktype: SOCK;
    ai_protocol: IPPROTO;
    ai_addrlen: socklen_t;
    ai_addr: *sockaddr;
    ai_canonname: *u8;
    ai_next: *addrinfo;
}

AI :: enum_flags u32 {
    PASSIVE :: 0x0001;
    CANONNAME :: 0x0002;
    NUMERICHOST :: 0x0004;
    V4MAPPED :: 0x0008;
    ALL :: 0x0010;
    ADDRCONFIG :: 0x0020;
    IDN :: 0x0040;
    CANONIDN :: 0x0080;
    NUMERICSERV :: 0x0400;

    AI_PASSIVE :: PASSIVE;
    AI_CANONNAME :: CANONNAME;
    AI_NUMERICHOST :: NUMERICHOST;
    AI_V4MAPPED :: V4MAPPED;
    AI_ALL :: ALL;
    AI_ADDRCONFIG :: ADDRCONFIG;
    AI_IDN :: IDN;
    AI_CANONIDN :: CANONIDN;
    AI_NUMERICSERV :: NUMERICSERV;
}

cmsghdr :: struct {
    cmsg_len: size_t;

    cmsg_level: s32;
    cmsg_type: s32;

}

fd_set :: struct {
    fds_bits: [1024 / (8 * size_of(__fd_mask))] __fd_mask;
}

gaicb :: struct {
    ar_name: *u8;
    ar_service: *u8;
    ar_request: *addrinfo;
    ar_result: *addrinfo;

    __return: s32;
    __glibc_reserved: [5] s32;
}

group_filter :: struct {

    gf_interface: u32;

    gf_group: sockaddr_storage;

    gf_fmode: u32;

    gf_numsrc: u32;

    gf_slist: [1] sockaddr_storage;
}

group_req :: struct {

    gr_interface: u32;

    gr_group: sockaddr_storage;
}

group_source_req :: struct {

    gsr_interface: u32;

    gsr_group: sockaddr_storage;

    gsr_source: sockaddr_storage;
}

hostent :: struct {
    h_name: *u8;
    h_aliases: **u8;
    h_addrtype: s32;
    h_length: s32;
    h_addr_list: **u8;
}

if_nameindex :: struct {
    if_index: u32;
    if_name: *u8;
}

ifaddr :: struct {
    ifa_addr: sockaddr;
    ifa_ifu: struct {
        ifu_broadaddr: sockaddr;

        #overlay (ifu_broadaddr) ifu_dstaddr: sockaddr;
    };

    iface :: struct {}
    ifa_ifp: *iface;
    ifa_next: *ifaddr;
}

ifaddrs :: struct {
    ifa_next: *ifaddrs;

    ifa_name: *u8;
    ifa_flags: u32;

    ifa_addr: *sockaddr;
    ifa_netmask: *sockaddr;
    ifa_ifu: struct {
        ifu_broadaddr: *sockaddr;

        #overlay (ifu_broadaddr) ifu_dstaddr: *sockaddr;
    };

    ifa_data: *void;
}

ifconf :: struct {
    ifc_len: s32;
    ifc_ifcu: struct {
        ifcu_buf: *u8;

        #overlay (ifcu_buf) ifcu_req: *ifreq;
    };
}

IFF :: enum u32 {
    UP :: 1;

    BROADCAST :: 2;

    DEBUG :: 4;

    LOOPBACK :: 8;

    POINTOPOINT :: 16;

    NOTRAILERS :: 32;

    RUNNING :: 64;

    NOARP :: 128;

    PROMISC :: 256;

    ALLMULTI :: 512;

    MASTER :: 1024;

    SLAVE :: 2048;

    MULTICAST :: 4096;

    PORTSEL :: 8192;

    AUTOMEDIA :: 16384;

    DYNAMIC :: 32768;

    IFF_UP :: UP;

    IFF_BROADCAST :: BROADCAST;

    IFF_DEBUG :: DEBUG;

    IFF_LOOPBACK :: LOOPBACK;

    IFF_POINTOPOINT :: POINTOPOINT;

    IFF_NOTRAILERS :: NOTRAILERS;

    IFF_RUNNING :: RUNNING;

    IFF_NOARP :: NOARP;

    IFF_PROMISC :: PROMISC;

    IFF_ALLMULTI :: ALLMULTI;

    IFF_MASTER :: MASTER;

    IFF_SLAVE :: SLAVE;

    IFF_MULTICAST :: MULTICAST;

    IFF_PORTSEL :: PORTSEL;

    IFF_AUTOMEDIA :: AUTOMEDIA;

    IFF_DYNAMIC :: DYNAMIC;
}

ifmap :: struct {
    mem_start: size_t;
    mem_end: size_t;
    base_addr: u16;
    irq: u8;
    dma: u8;
    port: u8;
}

ifreq :: struct {
    ifr_ifrn: struct {
        ifrn_name: [16] u8;
    };

    ifr_ifru: struct {
        ifru_map: ifmap;

        #overlay (ifru_map) ifru_addr: sockaddr;
        #overlay (ifru_map) ifru_dstaddr: sockaddr;
        #overlay (ifru_map) ifru_broadaddr: sockaddr;
        #overlay (ifru_map) ifru_netmask: sockaddr;
        #overlay (ifru_map) ifru_hwaddr: sockaddr;
        #overlay (ifru_map) ifru_flags: s16;
        #overlay (ifru_map) ifru_ivalue: s32;
        #overlay (ifru_map) ifru_mtu: s32;
        #overlay (ifru_map) ifru_slave: [16] u8;
        #overlay (ifru_map) ifru_newname: [16] u8;
        #overlay (ifru_map) ifru_data: *u8;
    };
}

in6_addr :: struct {
    __in6_u: struct {
        __u6_addr8: [16] u8;

        #overlay (__u6_addr8) __u6_addr16: [8] u16;
        #overlay (__u6_addr8) __u6_addr32: [4] u32;
    };
}

in6_pktinfo :: struct {
    ipi6_addr: in6_addr;
    ipi6_ifindex: u32;
}

in_addr :: struct {
    s_addr: in_addr_t;
}

in_pktinfo :: struct {
    ipi_ifindex: s32;
    ipi_spec_dst: in_addr;
    ipi_addr: in_addr;
}

ip6_mtuinfo :: struct {
    ip6m_addr: sockaddr_in6;
    ip6m_mtu: u32;
}

ip_mreq :: struct {

    imr_multiaddr: in_addr;

    imr_interface: in_addr;
}

ip_mreq_source :: struct {

    imr_multiaddr: in_addr;

    imr_interface: in_addr;

    imr_sourceaddr: in_addr;
}

ip_mreqn :: struct {
    imr_multiaddr: in_addr;
    imr_address: in_addr;
    imr_ifindex: s32;
}

ip_msfilter :: struct {

    imsf_multiaddr: in_addr;

    imsf_interface: in_addr;

    imsf_fmode: u32;

    imsf_numsrc: u32;

    imsf_slist: [1] in_addr;
}

ip_opts :: struct {
    ip_dst: in_addr;
    ip_opts: [40] u8;
}

IPPORT :: enum u32 {
    ECHO :: 7;
    DISCARD :: 9;
    SYSTAT :: 11;
    DAYTIME :: 13;
    NETSTAT :: 15;
    FTP :: 21;
    TELNET :: 23;
    SMTP :: 25;
    TIMESERVER :: 37;
    NAMESERVER :: 42;
    WHOIS :: 43;
    MTP :: 57;

    TFTP :: 69;
    RJE :: 77;
    FINGER :: 79;
    TTYLINK :: 87;
    SUPDUP :: 95;

    EXECSERVER :: 512;
    LOGINSERVER :: 513;
    CMDSERVER :: 514;
    EFSSERVER :: 520;

    BIFFUDP :: 512;
    WHOSERVER :: 513;
    ROUTESERVER :: 520;

    RESERVED :: 1024;

    USERRESERVED :: 5000;

    IPPORT_ECHO :: ECHO;
    IPPORT_DISCARD :: DISCARD;
    IPPORT_SYSTAT :: SYSTAT;
    IPPORT_DAYTIME :: DAYTIME;
    IPPORT_NETSTAT :: NETSTAT;
    IPPORT_FTP :: FTP;
    IPPORT_TELNET :: TELNET;
    IPPORT_SMTP :: SMTP;
    IPPORT_TIMESERVER :: TIMESERVER;
    IPPORT_NAMESERVER :: NAMESERVER;
    IPPORT_WHOIS :: WHOIS;
    IPPORT_MTP :: MTP;

    IPPORT_TFTP :: TFTP;
    IPPORT_RJE :: RJE;
    IPPORT_FINGER :: FINGER;
    IPPORT_TTYLINK :: TTYLINK;
    IPPORT_SUPDUP :: SUPDUP;

    IPPORT_EXECSERVER :: EXECSERVER;
    IPPORT_LOGINSERVER :: LOGINSERVER;
    IPPORT_CMDSERVER :: CMDSERVER;
    IPPORT_EFSSERVER :: EFSSERVER;

    IPPORT_BIFFUDP :: BIFFUDP;
    IPPORT_WHOSERVER :: WHOSERVER;
    IPPORT_ROUTESERVER :: ROUTESERVER;

    IPPORT_RESERVED :: RESERVED;

    IPPORT_USERRESERVED :: USERRESERVED;
}

IPPROTO :: enum u32 {
    IP :: 0;
    ICMP :: 1;
    IGMP :: 2;
    IPIP :: 4;
    TCP :: 6;
    EGP :: 8;
    PUP :: 12;
    UDP :: 17;
    IDP :: 22;
    TP :: 29;
    DCCP :: 33;
    IPV6 :: 41;
    RSVP :: 46;
    GRE :: 47;
    ESP :: 50;
    AH :: 51;
    MTP :: 92;
    BEETPH :: 94;
    ENCAP :: 98;
    PIM :: 103;
    COMP :: 108;
    SCTP :: 132;
    UDPLITE :: 136;
    MPLS :: 137;
    RAW :: 255;
    MAX :: 256;

    IPPROTO_IP :: IP;
    IPPROTO_ICMP :: ICMP;
    IPPROTO_IGMP :: IGMP;
    IPPROTO_IPIP :: IPIP;
    IPPROTO_TCP :: TCP;
    IPPROTO_EGP :: EGP;
    IPPROTO_PUP :: PUP;
    IPPROTO_UDP :: UDP;
    IPPROTO_IDP :: IDP;
    IPPROTO_TP :: TP;
    IPPROTO_DCCP :: DCCP;
    IPPROTO_IPV6 :: IPV6;
    IPPROTO_RSVP :: RSVP;
    IPPROTO_GRE :: GRE;
    IPPROTO_ESP :: ESP;
    IPPROTO_AH :: AH;
    IPPROTO_MTP :: MTP;
    IPPROTO_BEETPH :: BEETPH;
    IPPROTO_ENCAP :: ENCAP;
    IPPROTO_PIM :: PIM;
    IPPROTO_COMP :: COMP;
    IPPROTO_SCTP :: SCTP;
    IPPROTO_UDPLITE :: UDPLITE;
    IPPROTO_MPLS :: MPLS;
    IPPROTO_RAW :: RAW;
    IPPROTO_MAX :: MAX;
}

IPPROTO_1 :: enum u32 {
    HOPOPTS :: 0;

    ROUTING :: 43;

    FRAGMENT :: 44;

    ICMPV6 :: 58;

    NONE :: 59;

    DSTOPTS :: 60;

    MH :: 135;

    IPPROTO_HOPOPTS :: HOPOPTS;

    IPPROTO_ROUTING :: ROUTING;

    IPPROTO_FRAGMENT :: FRAGMENT;

    IPPROTO_ICMPV6 :: ICMPV6;

    IPPROTO_NONE :: NONE;

    IPPROTO_DSTOPTS :: DSTOPTS;

    IPPROTO_MH :: MH;
}

ipv6_mreq :: struct {

    ipv6mr_multiaddr: in6_addr;

    ipv6mr_interface: u32;
}

linger :: struct {
    l_onoff: s32;
    l_linger: s32;
}

mmsghdr :: struct {
    msg_hdr: msghdr;

    msg_len: u32;
}

MSG :: enum_flags s32 {
    OOB :: 0x1;

    PEEK :: 0x2;

    DONTROUTE :: 0x4;

    TRYHARD :: 0x4;

    CTRUNC :: 0x8;

    PROXY :: 0x10;

    TRUNC :: 0x20;

    DONTWAIT :: 0x40;

    EOR :: 0x80;

    WAITALL :: 0x100;

    FIN :: 0x200;

    SYN :: 0x400;

    CONFIRM :: 0x800;

    RST :: 0x1000;

    ERRQUEUE :: 0x2000;

    NOSIGNAL :: 0x4000;

    MORE :: 0x8000;

    WAITFORONE :: 0x10000;

    BATCH :: 0x40000;

    ZEROCOPY :: 0x4000000;

    FASTOPEN :: 0x20000000;

    CMSG_CLOEXEC :: 0x40000000;

    MSG_OOB :: OOB;

    MSG_PEEK :: PEEK;

    MSG_DONTROUTE :: DONTROUTE;

    MSG_TRYHARD :: TRYHARD;

    MSG_CTRUNC :: CTRUNC;

    MSG_PROXY :: PROXY;

    MSG_TRUNC :: TRUNC;

    MSG_DONTWAIT :: DONTWAIT;

    MSG_EOR :: EOR;

    MSG_WAITALL :: WAITALL;

    MSG_FIN :: FIN;

    MSG_SYN :: SYN;

    MSG_CONFIRM :: CONFIRM;

    MSG_RST :: RST;

    MSG_ERRQUEUE :: ERRQUEUE;

    MSG_NOSIGNAL :: NOSIGNAL;

    MSG_MORE :: MORE;

    MSG_WAITFORONE :: WAITFORONE;

    MSG_BATCH :: BATCH;

    MSG_ZEROCOPY :: ZEROCOPY;

    MSG_FASTOPEN :: FASTOPEN;

    MSG_CMSG_CLOEXEC :: CMSG_CLOEXEC;
}

msghdr :: struct {
    msg_name: *void;
    msg_namelen: socklen_t;

    msg_iov: *iovec;
    msg_iovlen: size_t;

    msg_control: *void;
    msg_controllen: size_t;

    msg_flags: s32;
}

netent :: struct {
    n_name: *u8;
    n_aliases: **u8;
    n_addrtype: s32;
    n_net: u32;
}

protoent :: struct {
    p_name: *u8;
    p_aliases: **u8;
    p_proto: s32;
}

SCM :: enum u32 {
    RIGHTS :: 1;

    CREDENTIALS :: 2;

    SCM_WIFI_STATUS :: SO_WIFI_STATUS;

    SCM_TIMESTAMPING_OPT_STATS :: 54;

    SCM_TIMESTAMPING_PKTINFO :: 58;

    SCM_TXTIME :: SO_TXTIME;

    SCM_TIMESTAMP :: SO_TIMESTAMP;
    SCM_TIMESTAMPNS :: SO_TIMESTAMPNS;
    SCM_TIMESTAMPING :: SO_TIMESTAMPING;

    SCM_RIGHTS :: RIGHTS;

    SCM_CREDENTIALS :: CREDENTIALS;
}

servent :: struct {
    s_name: *u8;
    s_aliases: **u8;
    s_port: s32;
    s_proto: *u8;
}

SHUT :: enum u32 {
    RD :: 0;

    WR :: 1;

    RDWR :: 2;

    SHUT_RD :: RD;

    SHUT_WR :: WR;

    SHUT_RDWR :: RDWR;
}

SOCK :: enum u32 {
    STREAM :: 1;
    DGRAM :: 2;
    RAW :: 3;
    RDM :: 4;
    SEQPACKET :: 5;
    DCCP :: 6;
    PACKET :: 10;
    CLOEXEC :: 524288;
    NONBLOCK :: 2048;

    SOCK_STREAM :: STREAM;
    SOCK_DGRAM :: DGRAM;
    SOCK_RAW :: RAW;
    SOCK_RDM :: RDM;
    SOCK_SEQPACKET :: SEQPACKET;
    SOCK_DCCP :: DCCP;
    SOCK_PACKET :: PACKET;
    SOCK_CLOEXEC :: CLOEXEC;
    SOCK_NONBLOCK :: NONBLOCK;
}

sockaddr :: struct {
    sa_family: sa_family_t;
    sa_data: [14] u8;
}

sockaddr_in :: struct {
    sin_family: sa_family_t;
    sin_port: in_port_t;
    sin_addr: in_addr;

    sin_zero: [8] u8;
}

sockaddr_in6 :: struct {
    sin6_family: sa_family_t;
    sin6_port: in_port_t;
    sin6_flowinfo: u32;
    sin6_addr: in6_addr;
    sin6_scope_id: u32;
}

sockaddr_storage :: struct {
    ss_family: sa_family_t;
    __ss_padding: [128 - 2 - size_of(size_t)] u8;
    __ss_align: size_t;
}

TCP :: enum u32 {
    ESTABLISHED :: 1;
    SYN_SENT :: 2;
    SYN_RECV :: 3;
    FIN_WAIT1 :: 4;
    FIN_WAIT2 :: 5;
    TIME_WAIT :: 6;
    CLOSE :: 7;
    CLOSE_WAIT :: 8;
    LAST_ACK :: 9;
    LISTEN :: 10;
    CLOSING :: 11;

    TCP_ESTABLISHED :: ESTABLISHED;
    TCP_SYN_SENT :: SYN_SENT;
    TCP_SYN_RECV :: SYN_RECV;
    TCP_FIN_WAIT1 :: FIN_WAIT1;
    TCP_FIN_WAIT2 :: FIN_WAIT2;
    TCP_TIME_WAIT :: TIME_WAIT;
    TCP_CLOSE :: CLOSE;
    TCP_CLOSE_WAIT :: CLOSE_WAIT;
    TCP_LAST_ACK :: LAST_ACK;
    TCP_LISTEN :: LISTEN;
    TCP_CLOSING :: CLOSING;
}

TCP_1 :: enum u32 {
    NO_QUEUE :: 0;
    RECV_QUEUE :: 1;
    SEND_QUEUE :: 2;
    QUEUES_NR :: 3;

    TCP_NO_QUEUE :: NO_QUEUE;
    TCP_RECV_QUEUE :: RECV_QUEUE;
    TCP_SEND_QUEUE :: SEND_QUEUE;
    TCP_QUEUES_NR :: QUEUES_NR;
}

tcp_ca_state :: enum u32 {
    Open :: 0;
    Disorder :: 1;
    CWR :: 2;
    Recovery :: 3;
    Loss :: 4;

    TCP_CA_Open :: Open;
    TCP_CA_Disorder :: Disorder;
    TCP_CA_CWR :: CWR;
    TCP_CA_Recovery :: Recovery;
    TCP_CA_Loss :: Loss;
}

tcp_cookie_transactions :: struct {
    tcpct_flags: u16;
    __tcpct_pad1: u8;
    tcpct_cookie_desired: u8;
    tcpct_s_data_desired: u16;
    tcpct_used: u16;
    tcpct_value: [536] u8;
}

tcp_info :: struct {
    tcpi_state: u8;
    tcpi_ca_state: u8;
    tcpi_retransmits: u8;
    tcpi_probes: u8;
    tcpi_backoff: u8;
    tcpi_options: u8;
    __bitfield: u8;

    tcpi_rto: u32;
    tcpi_ato: u32;
    tcpi_snd_mss: u32;
    tcpi_rcv_mss: u32;

    tcpi_unacked: u32;
    tcpi_sacked: u32;
    tcpi_lost: u32;
    tcpi_retrans: u32;
    tcpi_fackets: u32;

    tcpi_last_data_sent: u32;
    tcpi_last_ack_sent: u32;
    tcpi_last_data_recv: u32;
    tcpi_last_ack_recv: u32;

    tcpi_pmtu: u32;
    tcpi_rcv_ssthresh: u32;
    tcpi_rtt: u32;
    tcpi_rttvar: u32;
    tcpi_snd_ssthresh: u32;
    tcpi_snd_cwnd: u32;
    tcpi_advmss: u32;
    tcpi_reordering: u32;

    tcpi_rcv_rtt: u32;
    tcpi_rcv_space: u32;

    tcpi_total_retrans: u32;
}

tcp_md5sig :: struct {
    tcpm_addr: sockaddr_storage;
    tcpm_flags: u8;
    tcpm_prefixlen: u8;
    tcpm_keylen: u16;
    __tcpm_pad: u32;
    tcpm_key: [80] u8;
}

tcp_repair_opt :: struct {
    opt_code: u32;
    opt_val: u32;
}

tcp_repair_window :: struct {
    snd_wl1: u32;
    snd_wnd: u32;
    max_window: u32;
    rcv_wnd: u32;
    rcv_wup: u32;
}

tcp_zerocopy_receive :: struct {
    address: u64;
    length: u32;
    recv_skip_hint: u32;
}

tcphdr :: struct {
    struct {
        using anon_struct: struct {
            th_sport: u16;
            th_dport: u16;
            th_seq: tcp_seq;
            th_ack: tcp_seq;

            __bitfield: u8;

            th_flags: u8;

            th_win: u16;
            th_sum: u16;
            th_urp: u16;
        };

        #overlay (anon_struct) using anon_struct_1: struct {
            source: u16;
            dest: u16;
            seq: u32;
            ack_seq: u32;

            __bitfield_1: u16;

            window: u16;
            check: u16;
            urg_ptr: u16;
        };
    }
}

ucred :: struct {
    pid: pid_t;
    uid: uid_t;
    gid: gid_t;
}

__cmsg_nxthdr :: (__mhdr: *msghdr, __cmsg: *cmsghdr) -> *cmsghdr #foreign libc;

__h_errno_location :: () -> *s32 #foreign libc;

accept :: (__fd: s32, __addr: *sockaddr, __addr_len: *socklen_t) -> s32 #foreign libc;

accept4 :: (__fd: s32, __addr: *sockaddr, __addr_len: *socklen_t, __flags: SOCK) -> s32 #foreign libc;

bind :: (__fd: s32, __addr: *sockaddr, __len: socklen_t) -> s32 #foreign libc;

bindresvport :: (__sockfd: s32, __sock_in: *sockaddr_in) -> s32 #foreign libc;

connect :: (__fd: s32, __addr: *sockaddr, __len: socklen_t) -> s32 #foreign libc;

endhostent :: () -> void #foreign libc;

endnetent :: () -> void #foreign libc;

endnetgrent :: () -> void #foreign libc;

endprotoent :: () -> void #foreign libc;

endservent :: () -> void #foreign libc;

freeaddrinfo :: (__ai: *addrinfo) -> void #foreign libc; @FreesArgument

freeifaddrs :: (__ifa: *ifaddrs) -> void #foreign libc;

gai_strerror :: (__ecode: s32) -> *u8 #foreign libc;

getaddrinfo :: (__name: *u8, __service: *u8, __req: *addrinfo, __pai: **addrinfo) -> s32 #foreign libc;

gethostbyaddr :: (__addr: *void, __len: u32, __type: s32) -> *hostent #foreign libc;

gethostbyaddr_r :: (__addr: *void, __len: u32, __type: s32, __result_buf: *hostent, __buf: *u8, __buflen: size_t, __result: **hostent, __h_errnop: *s32) -> s32 #foreign libc;

gethostbyname :: (__name: *u8) -> *hostent #foreign libc;

gethostbyname2 :: (__name: *u8, __af: s32) -> *hostent #foreign libc;

gethostbyname2_r :: (__name: *u8, __af: s32, __result_buf: *hostent, __buf: *u8, __buflen: size_t, __result: **hostent, __h_errnop: *s32) -> s32 #foreign libc;

gethostbyname_r :: (__name: *u8, __result_buf: *hostent, __buf: *u8, __buflen: size_t, __result: **hostent, __h_errnop: *s32) -> s32 #foreign libc;

gethostent :: () -> *hostent #foreign libc;

gethostent_r :: (__result_buf: *hostent, __buf: *u8, __buflen: size_t, __result: **hostent, __h_errnop: *s32) -> s32 #foreign libc;

getifaddrs :: (__ifap: **ifaddrs) -> s32 #foreign libc;

getipv4sourcefilter :: (__s: s32, __interface_addr: in_addr, __group: in_addr, __fmode: *u32, __numsrc: *u32, __slist: *in_addr) -> s32 #foreign libc;

getnameinfo :: (__sa: *sockaddr, __salen: socklen_t, __host: *u8, __hostlen: socklen_t, __serv: *u8, __servlen: socklen_t, __flags: s32) -> s32 #foreign libc;

getnetbyaddr :: (__net: u32, __type: s32) -> *netent #foreign libc;

getnetbyaddr_r :: (__net: u32, __type: s32, __result_buf: *netent, __buf: *u8, __buflen: size_t, __result: **netent, __h_errnop: *s32) -> s32 #foreign libc;

getnetbyname :: (__name: *u8) -> *netent #foreign libc;

getnetbyname_r :: (__name: *u8, __result_buf: *netent, __buf: *u8, __buflen: size_t, __result: **netent, __h_errnop: *s32) -> s32 #foreign libc;

getnetent :: () -> *netent #foreign libc;

getnetent_r :: (__result_buf: *netent, __buf: *u8, __buflen: size_t, __result: **netent, __h_errnop: *s32) -> s32 #foreign libc;

getnetgrent :: (__hostp: **u8, __userp: **u8, __domainp: **u8) -> s32 #foreign libc;

getnetgrent_r :: (__hostp: **u8, __userp: **u8, __domainp: **u8, __buffer: *u8, __buflen: size_t) -> s32 #foreign libc;

getpeername :: (__fd: s32, __addr: *sockaddr, __len: *socklen_t) -> s32 #foreign libc;

getprotobyname :: (__name: *u8) -> *protoent #foreign libc;

getprotobyname_r :: (__name: *u8, __result_buf: *protoent, __buf: *u8, __buflen: size_t, __result: **protoent) -> s32 #foreign libc;

getprotobynumber :: (__proto: s32) -> *protoent #foreign libc;

getprotobynumber_r :: (__proto: s32, __result_buf: *protoent, __buf: *u8, __buflen: size_t, __result: **protoent) -> s32 #foreign libc;

getprotoent :: () -> *protoent #foreign libc;

getprotoent_r :: (__result_buf: *protoent, __buf: *u8, __buflen: size_t, __result: **protoent) -> s32 #foreign libc;

getservbyname :: (__name: *u8, __proto: *u8) -> *servent #foreign libc;

getservbyname_r :: (__name: *u8, __proto: *u8, __result_buf: *servent, __buf: *u8, __buflen: size_t, __result: **servent) -> s32 #foreign libc;

getservbyport :: (__port: s32, __proto: *u8) -> *servent #foreign libc;

getservbyport_r :: (__port: s32, __proto: *u8, __result_buf: *servent, __buf: *u8, __buflen: size_t, __result: **servent) -> s32 #foreign libc;

getservent :: () -> *servent #foreign libc;

getservent_r :: (__result_buf: *servent, __buf: *u8, __buflen: size_t, __result: **servent) -> s32 #foreign libc;

getsockname :: (__fd: s32, __addr: *sockaddr, __len: *socklen_t) -> s32 #foreign libc;

getsockopt :: (__fd: s32, __level: s32, __optname: s32, __optval: *void, __optlen: *socklen_t) -> s32 #foreign libc;

getsourcefilter :: (__s: s32, __interface_addr: u32, __group: *sockaddr, __grouplen: socklen_t, __fmode: *u32, __numsrc: *u32, __slist: *sockaddr_storage) -> s32 #foreign libc;

herror :: (__str: *u8) -> void #foreign libc;

hstrerror :: (__err_num: s32) -> *u8 #foreign libc;

htonl :: (__hostlong: u32) -> u32 #foreign libc;

htons :: (__hostshort: u16) -> u16 #foreign libc;

if_freenameindex :: (__ptr: *if_nameindex) -> void #foreign libc;

if_indextoname :: (__ifindex: u32, __ifname: *u8) -> *u8 #foreign libc;

if_nameindex_ :: () -> *if_nameindex #foreign libc "if_nameindex";

if_nametoindex :: (__ifname: *u8) -> u32 #foreign libc;

in6addr_any: in6_addr #elsewhere libc;

in6addr_loopback: in6_addr #elsewhere libc;

inet6_opt_append :: (__extbuf: *void, __extlen: socklen_t, __offset: s32, __type: u8, __len: socklen_t, __align: u8, __databufp: **void) -> s32 #foreign libc;

inet6_opt_find :: (__extbuf: *void, __extlen: socklen_t, __offset: s32, __type: u8, __lenp: *socklen_t, __databufp: **void) -> s32 #foreign libc;

inet6_opt_finish :: (__extbuf: *void, __extlen: socklen_t, __offset: s32) -> s32 #foreign libc;

inet6_opt_get_val :: (__databuf: *void, __offset: s32, __val: *void, __vallen: socklen_t) -> s32 #foreign libc;

inet6_opt_init :: (__extbuf: *void, __extlen: socklen_t) -> s32 #foreign libc;

inet6_opt_next :: (__extbuf: *void, __extlen: socklen_t, __offset: s32, __typep: *u8, __lenp: *socklen_t, __databufp: **void) -> s32 #foreign libc;

inet6_opt_set_val :: (__databuf: *void, __offset: s32, __val: *void, __vallen: socklen_t) -> s32 #foreign libc;

inet6_option_alloc :: (__cmsg: *cmsghdr, __datalen: s32, __multx: s32, __plusy: s32) -> *u8 #foreign libc;

inet6_option_append :: (__cmsg: *cmsghdr, __typep: *u8, __multx: s32, __plusy: s32) -> s32 #foreign libc;

inet6_option_find :: (__cmsg: *cmsghdr, __tptrp: **u8, __type: s32) -> s32 #foreign libc;

inet6_option_init :: (__bp: *void, __cmsgp: **cmsghdr, __type: s32) -> s32 #foreign libc;

inet6_option_next :: (__cmsg: *cmsghdr, __tptrp: **u8) -> s32 #foreign libc;

inet6_option_space :: (__nbytes: s32) -> s32 #foreign libc;

inet6_rth_add :: (__bp: *void, __addr: *in6_addr) -> s32 #foreign libc;

inet6_rth_getaddr :: (__bp: *void, __index: s32) -> *in6_addr #foreign libc;

inet6_rth_init :: (__bp: *void, __bp_len: socklen_t, __type: s32, __segments: s32) -> *void #foreign libc;

inet6_rth_reverse :: (__in: *void, __out: *void) -> s32 #foreign libc;

inet6_rth_segments :: (__bp: *void) -> s32 #foreign libc;

inet6_rth_space :: (__type: s32, __segments: s32) -> socklen_t #foreign libc;

inet_addr :: (__cp: *u8) -> in_addr_t #foreign libc;

inet_aton :: (__cp: *u8, __inp: *in_addr) -> s32 #foreign libc;

inet_lnaof :: (__in: in_addr) -> in_addr_t #foreign libc;

inet_makeaddr :: (__net: in_addr_t, __host: in_addr_t) -> in_addr #foreign libc;

inet_netof :: (__in: in_addr) -> in_addr_t #foreign libc;

inet_network :: (__cp: *u8) -> in_addr_t #foreign libc;

inet_nsap_addr :: (__cp: *u8, __buf: *u8, __len: s32) -> u32 #foreign libc;

inet_nsap_ntoa :: (__len: s32, __cp: *u8, __buf: *u8) -> *u8 #foreign libc;

inet_ntoa :: (__in: in_addr) -> *u8 #foreign libc;

inet_ntop :: (__af: s32, __cp: *void, __buf: *u8, __len: socklen_t) -> *u8 #foreign libc;

inet_pton :: (__af: s32, __cp: *u8, __buf: *void) -> s32 #foreign libc;

innetgr :: (__netgroup: *u8, __host: *u8, __user: *u8, __domain: *u8) -> s32 #foreign libc;

iruserok :: (__raddr: u32, __suser: s32, __remuser: *u8, __locuser: *u8) -> s32 #foreign libc;

iruserok_af :: (__raddr: *void, __suser: s32, __remuser: *u8, __locuser: *u8, __af: sa_family_t) -> s32 #foreign libc;

isfdtype :: (__fd: s32, __fdtype: s32) -> s32 #foreign libc;

listen :: (__fd: s32, __n: s32) -> s32 #foreign libc;

ntohl :: (__netlong: u32) -> u32 #foreign libc;

ntohs :: (__netshort: u16) -> u16 #foreign libc;

pselect :: (__nfds: s32, __readfds: *fd_set, __writefds: *fd_set, __exceptfds: *fd_set, __timeout: *timespec, __sigmask: *__sigset_t) -> s32 #foreign libc;

rcmd :: (__ahost: **u8, __rport: u16, __locuser: *u8, __remuser: *u8, __cmd: *u8, __fd2p: *s32) -> s32 #foreign libc;

rcmd_af :: (__ahost: **u8, __rport: u16, __locuser: *u8, __remuser: *u8, __cmd: *u8, __fd2p: *s32, __af: sa_family_t) -> s32 #foreign libc;

recv :: (__fd: s32, __buf: *void, __n: size_t, __flags: MSG) -> ssize_t #foreign libc;

recvfrom :: (__fd: s32, __buf: *void, __n: size_t, __flags: MSG, __addr: *sockaddr, __addr_len: *socklen_t) -> ssize_t #foreign libc;

recvmmsg :: (__fd: s32, __vmessages: *mmsghdr, __vlen: u32, __flags: MSG, __tmo: *timespec) -> s32 #foreign libc;

recvmsg :: (__fd: s32, __message: *msghdr, __flags: MSG) -> ssize_t #foreign libc;

rexec :: (__ahost: **u8, __rport: s32, __name: *u8, __pass: *u8, __cmd: *u8, __fd2p: *s32) -> s32 #foreign libc;

rexec_af :: (__ahost: **u8, __rport: s32, __name: *u8, __pass: *u8, __cmd: *u8, __fd2p: *s32, __af: sa_family_t) -> s32 #foreign libc;

rresvport :: (__alport: *s32) -> s32 #foreign libc;

rresvport_af :: (__alport: *s32, __af: sa_family_t) -> s32 #foreign libc;

ruserok :: (__rhost: *u8, __suser: s32, __remuser: *u8, __locuser: *u8) -> s32 #foreign libc;

ruserok_af :: (__rhost: *u8, __suser: s32, __remuser: *u8, __locuser: *u8, __af: sa_family_t) -> s32 #foreign libc;

select :: (__nfds: s32, __readfds: *fd_set, __writefds: *fd_set, __exceptfds: *fd_set, __timeout: *TIMEVAL) -> s32 #foreign libc;

send :: (__fd: s32, __buf: *void, __n: size_t, __flags: MSG) -> ssize_t #foreign libc;

sendmmsg :: (__fd: s32, __vmessages: *mmsghdr, __vlen: u32, __flags: MSG) -> s32 #foreign libc;

sendmsg :: (__fd: s32, __message: *msghdr, __flags: MSG) -> ssize_t #foreign libc;

sendto :: (__fd: s32, __buf: *void, __n: size_t, __flags: MSG, __addr: *sockaddr, __addr_len: socklen_t) -> ssize_t #foreign libc;

sethostent :: (__stay_open: s32) -> void #foreign libc;

setipv4sourcefilter :: (__s: s32, __interface_addr: in_addr, __group: in_addr, __fmode: u32, __numsrc: u32, __slist: *in_addr) -> s32 #foreign libc;

setnetent :: (__stay_open: s32) -> void #foreign libc;

setnetgrent :: (__netgroup: *u8) -> s32 #foreign libc;

setprotoent :: (__stay_open: s32) -> void #foreign libc;

setservent :: (__stay_open: s32) -> void #foreign libc;

setsockopt :: (__fd: s32, __level: s32, __optname: s32, __optval: *void, __optlen: socklen_t) -> s32 #foreign libc;

setsourcefilter :: (__s: s32, __interface_addr: u32, __group: *sockaddr, __grouplen: socklen_t, __fmode: u32, __numsrc: u32, __slist: *sockaddr_storage) -> s32 #foreign libc;

shutdown :: (__fd: s32, __how: SHUT) -> s32 #foreign libc;

sockatmark :: (__fd: s32) -> s32 #foreign libc;

socket :: (__domain: s32, __type: SOCK, __protocol: IPPROTO) -> s32 #foreign libc;

socketpair :: (__domain: s32, __type: SOCK, __protocol: IPPROTO, __fds: *[2] s32) -> s32 #foreign libc;

__fd_mask :: ssize_t;

__USE_KERNEL_IPV6_DEFS :: 0;

_PATH_HEQUIV :: "/etc/hosts.equiv";

_PATH_HOSTS :: "/etc/hosts";

_PATH_NETWORKS :: "/etc/networks";

_PATH_NSSWITCH_CONF :: "/etc/nsswitch.conf";

_PATH_PROTOCOLS :: "/etc/protocols";

_PATH_SERVICES :: "/etc/services";

AF_ALG :: PF_ALG;

AF_APPLETALK :: PF_APPLETALK;

AF_ASH :: PF_ASH;

AF_ATMPVC :: PF_ATMPVC;

AF_ATMSVC :: PF_ATMSVC;

AF_AX25 :: PF_AX25;

AF_BLUETOOTH :: PF_BLUETOOTH;

AF_BRIDGE :: PF_BRIDGE;

AF_CAIF :: PF_CAIF;

AF_CAN :: PF_CAN;

AF_DECnet :: PF_DECnet;

AF_ECONET :: PF_ECONET;

AF_FILE :: PF_FILE;

AF_IB :: PF_IB;

AF_IEEE802154 :: PF_IEEE802154;

AF_INET :: PF_INET;

AF_INET6 :: PF_INET6;

AF_IPX :: PF_IPX;

AF_IRDA :: PF_IRDA;

AF_ISDN :: PF_ISDN;

AF_IUCV :: PF_IUCV;

AF_KCM :: PF_KCM;

AF_KEY :: PF_KEY;

AF_LLC :: PF_LLC;

AF_LOCAL :: PF_LOCAL;

AF_MAX :: PF_MAX;

AF_MPLS :: PF_MPLS;

AF_NETBEUI :: PF_NETBEUI;

AF_NETLINK :: PF_NETLINK;

AF_NETROM :: PF_NETROM;

AF_NFC :: PF_NFC;

AF_PACKET :: PF_PACKET;

AF_PHONET :: PF_PHONET;

AF_PPPOX :: PF_PPPOX;

AF_QIPCRTR :: PF_QIPCRTR;

AF_RDS :: PF_RDS;

AF_ROSE :: PF_ROSE;

AF_ROUTE :: PF_ROUTE;

AF_RXRPC :: PF_RXRPC;

AF_SECURITY :: PF_SECURITY;

AF_SMC :: PF_SMC;

AF_SNA :: PF_SNA;

AF_TIPC :: PF_TIPC;

AF_UNIX :: PF_UNIX;

AF_UNSPEC :: PF_UNSPEC;

AF_VSOCK :: PF_VSOCK;

AF_WANPIPE :: PF_WANPIPE;

AF_X25 :: PF_X25;

AF_XDP :: PF_XDP;

EAI_ADDRFAMILY :: -9;

EAI_AGAIN :: -3;

EAI_ALLDONE :: -103;

EAI_BADFLAGS :: -1;

EAI_CANCELED :: -101;

EAI_FAIL :: -4;

EAI_FAMILY :: -6;

EAI_IDN_ENCODE :: -105;

EAI_INPROGRESS :: -100;

EAI_INTR :: -104;

EAI_MEMORY :: -10;

EAI_NODATA :: -5;

EAI_NONAME :: -2;

EAI_NOTCANCELED :: -102;

EAI_OVERFLOW :: -12;

EAI_SERVICE :: -8;

EAI_SOCKTYPE :: -7;

EAI_SYSTEM :: -11;

fd_mask :: __fd_mask;

GAI_NOWAIT :: 1;

GAI_WAIT :: 0;

HOST_NOT_FOUND :: 1;

IF_NAMESIZE :: 16;

IFHWADDRLEN :: 6;

IFNAMSIZ :: IF_NAMESIZE;

in_addr_t :: u32;

IN_CLASSA_HOST :: 0xffffffff & ~IN_CLASSA_NET;

IN_CLASSA_MAX :: 128;

IN_CLASSA_NET :: 0xff000000;

IN_CLASSA_NSHIFT :: 24;

IN_CLASSB_HOST :: 0xffffffff & ~IN_CLASSB_NET;

IN_CLASSB_MAX :: 65536;

IN_CLASSB_NET :: 0xffff0000;

IN_CLASSB_NSHIFT :: 16;

IN_CLASSC_HOST :: 0xffffffff & ~IN_CLASSC_NET;

IN_CLASSC_NET :: 0xffffff00;

IN_CLASSC_NSHIFT :: 8;

IN_LOOPBACKNET :: 127;

in_port_t :: u16;

INADDR_ALLHOSTS_GROUP :: cast(in_addr_t) 0xe0000001;

INADDR_ALLRTRS_GROUP :: cast(in_addr_t) 0xe0000002;

INADDR_ALLSNOOPERS_GROUP :: cast(in_addr_t) 0xe000006a;

INADDR_ANY :: cast(in_addr_t) 0x00000000;

INADDR_BROADCAST :: cast(in_addr_t) 0xffffffff;

INADDR_LOOPBACK :: cast(in_addr_t) 0x7f000001;

INADDR_MAX_LOCAL_GROUP :: cast(in_addr_t) 0xe00000ff;

INADDR_NONE :: cast(in_addr_t) 0xffffffff;

INADDR_UNSPEC_GROUP :: cast(in_addr_t) 0xe0000000;

INET6_ADDRSTRLEN :: 46;

INET_ADDRSTRLEN :: 16;

IP_ADD_MEMBERSHIP :: 35;

IP_ADD_SOURCE_MEMBERSHIP :: 39;

IP_BIND_ADDRESS_NO_PORT :: 24;

IP_BLOCK_SOURCE :: 38;

IP_CHECKSUM :: 23;

IP_DEFAULT_MULTICAST_LOOP :: 1;

IP_DEFAULT_MULTICAST_TTL :: 1;

IP_DROP_MEMBERSHIP :: 36;

IP_DROP_SOURCE_MEMBERSHIP :: 40;

IP_FREEBIND :: 15;

IP_HDRINCL :: 3;

IP_IPSEC_POLICY :: 16;

IP_MAX_MEMBERSHIPS :: 20;

IP_MINTTL :: 21;

IP_MSFILTER :: 41;

IP_MTU :: 14;

IP_MTU_DISCOVER :: 10;

IP_MULTICAST_ALL :: 49;

IP_MULTICAST_IF :: 32;

IP_MULTICAST_LOOP :: 34;

IP_MULTICAST_TTL :: 33;

IP_NODEFRAG :: 22;

IP_OPTIONS :: 4;

IP_ORIGDSTADDR :: 20;

IP_PASSSEC :: 18;

IP_PKTINFO :: 8;

IP_PKTOPTIONS :: 9;

IP_PMTUDISC :: 10;

IP_PMTUDISC_DO :: 2;

IP_PMTUDISC_DONT :: 0;

IP_PMTUDISC_INTERFACE :: 4;

IP_PMTUDISC_OMIT :: 5;

IP_PMTUDISC_PROBE :: 3;

IP_PMTUDISC_WANT :: 1;

IP_RECVERR :: 11;

IP_RECVFRAGSIZE :: 25;

IP_RECVOPTS :: 6;

IP_RECVORIGDSTADDR :: IP_ORIGDSTADDR;

IP_RECVRETOPTS :: IP_RETOPTS;

IP_RECVTOS :: 13;

IP_RECVTTL :: 12;

IP_RETOPTS :: 7;

IP_ROUTER_ALERT :: 5;

IP_TOS :: 1;

IP_TRANSPARENT :: 19;

IP_TTL :: 2;

IP_UNBLOCK_SOURCE :: 37;

IP_UNICAST_IF :: 50;

IP_XFRM_POLICY :: 17;

IPPORT_RESERVED :: 1024;

IPV6_2292DSTOPTS :: 4;

IPV6_2292HOPLIMIT :: 8;

IPV6_2292HOPOPTS :: 3;

IPV6_2292PKTINFO :: 2;

IPV6_2292PKTOPTIONS :: 6;

IPV6_2292RTHDR :: 5;

IPV6_ADD_MEMBERSHIP :: IPV6_JOIN_GROUP;

IPV6_ADDR_PREFERENCES :: 72;

IPV6_ADDRFORM :: 1;

IPV6_AUTHHDR :: 10;

IPV6_AUTOFLOWLABEL :: 70;

IPV6_CHECKSUM :: 7;

IPV6_DONTFRAG :: 62;

IPV6_DROP_MEMBERSHIP :: IPV6_LEAVE_GROUP;

IPV6_DSTOPTS :: 59;

IPV6_FREEBIND :: 78;

IPV6_HDRINCL :: 36;

IPV6_HOPLIMIT :: 52;

IPV6_HOPOPTS :: 54;

IPV6_IPSEC_POLICY :: 34;

IPV6_JOIN_ANYCAST :: 27;

IPV6_JOIN_GROUP :: 20;

IPV6_LEAVE_ANYCAST :: 28;

IPV6_LEAVE_GROUP :: 21;

IPV6_MINHOPCOUNT :: 73;

IPV6_MTU :: 24;

IPV6_MTU_DISCOVER :: 23;

IPV6_MULTICAST_ALL :: 29;

IPV6_MULTICAST_HOPS :: 18;

IPV6_MULTICAST_IF :: 17;

IPV6_MULTICAST_LOOP :: 19;

IPV6_NEXTHOP :: 9;

IPV6_ORIGDSTADDR :: 74;

IPV6_PATHMTU :: 61;

IPV6_PKTINFO :: 50;

IPV6_PMTUDISC_DO :: 2;

IPV6_PMTUDISC_DONT :: 0;

IPV6_PMTUDISC_INTERFACE :: 4;

IPV6_PMTUDISC_OMIT :: 5;

IPV6_PMTUDISC_PROBE :: 3;

IPV6_PMTUDISC_WANT :: 1;

IPV6_RECVDSTOPTS :: 58;

IPV6_RECVERR :: 25;

IPV6_RECVFRAGSIZE :: 77;

IPV6_RECVHOPLIMIT :: 51;

IPV6_RECVHOPOPTS :: 53;

IPV6_RECVORIGDSTADDR :: IPV6_ORIGDSTADDR;

IPV6_RECVPATHMTU :: 60;

IPV6_RECVPKTINFO :: 49;

IPV6_RECVRTHDR :: 56;

IPV6_RECVTCLASS :: 66;

IPV6_ROUTER_ALERT :: 22;

IPV6_ROUTER_ALERT_ISOLATE :: 30;

IPV6_RTHDR :: 57;

IPV6_RTHDR_LOOSE :: 0;

IPV6_RTHDR_STRICT :: 1;

IPV6_RTHDR_TYPE_0 :: 0;

IPV6_RTHDRDSTOPTS :: 55;

IPV6_RXDSTOPTS :: IPV6_DSTOPTS;

IPV6_RXHOPOPTS :: IPV6_HOPOPTS;

IPV6_TCLASS :: 67;

IPV6_TRANSPARENT :: 75;

IPV6_UNICAST_HOPS :: 16;

IPV6_UNICAST_IF :: 76;

IPV6_V6ONLY :: 26;

IPV6_XFRM_POLICY :: 35;

MCAST_BLOCK_SOURCE :: 43;

MCAST_EXCLUDE :: 0;

MCAST_INCLUDE :: 1;

MCAST_JOIN_GROUP :: 42;

MCAST_JOIN_SOURCE_GROUP :: 46;

MCAST_LEAVE_GROUP :: 45;

MCAST_LEAVE_SOURCE_GROUP :: 47;

MCAST_MSFILTER :: 48;

MCAST_UNBLOCK_SOURCE :: 44;

NETDB_INTERNAL :: -1;

NETDB_SUCCESS :: 0;

NI_DGRAM :: 16;

NI_IDN :: 32;

NI_MAXHOST :: 1025;

NI_MAXSERV :: 32;

NI_NAMEREQD :: 8;

NI_NOFQDN :: 4;

NI_NUMERICHOST :: 1;

NI_NUMERICSERV :: 2;

NO_ADDRESS :: NO_DATA;

NO_DATA :: 4;

NO_RECOVERY :: 3;

PF_ALG :: 38;

PF_APPLETALK :: 5;

PF_ASH :: 18;

PF_ATMPVC :: 8;

PF_ATMSVC :: 20;

PF_AX25 :: 3;

PF_BLUETOOTH :: 31;

PF_BRIDGE :: 7;

PF_CAIF :: 37;

PF_CAN :: 29;

PF_DECnet :: 12;

PF_ECONET :: 19;

PF_FILE :: PF_LOCAL;

PF_IB :: 27;

PF_IEEE802154 :: 36;

PF_INET :: 2;

PF_INET6 :: 10;

PF_IPX :: 4;

PF_IRDA :: 23;

PF_ISDN :: 34;

PF_IUCV :: 32;

PF_KCM :: 41;

PF_KEY :: 15;

PF_LLC :: 26;

PF_LOCAL :: 1;

PF_MAX :: 45;

PF_MPLS :: 28;

PF_NETBEUI :: 13;

PF_NETLINK :: 16;

PF_NETROM :: 6;

PF_NFC :: 39;

PF_PACKET :: 17;

PF_PHONET :: 35;

PF_PPPOX :: 24;

PF_QIPCRTR :: 42;

PF_RDS :: 21;

PF_ROSE :: 11;

PF_ROUTE :: PF_NETLINK;

PF_RXRPC :: 33;

PF_SECURITY :: 14;

PF_SMC :: 43;

PF_SNA :: 22;

PF_TIPC :: 30;

PF_UNIX :: PF_LOCAL;

PF_UNSPEC :: 0;

PF_VSOCK :: 40;

PF_WANPIPE :: 25;

PF_X25 :: 9;

PF_XDP :: 44;

sa_family_t :: u16;

SO_ACCEPTCONN :: 30;

SO_ATTACH_BPF :: 50;

SO_ATTACH_FILTER :: 26;

SO_ATTACH_REUSEPORT_CBPF :: 51;

SO_ATTACH_REUSEPORT_EBPF :: 52;

SO_BINDTODEVICE :: 25;

SO_BINDTOIFINDEX :: 62;

SO_BPF_EXTENSIONS :: 48;

SO_BROADCAST :: 6;

SO_BSDCOMPAT :: 14;

SO_BUSY_POLL :: 46;

SO_CNX_ADVICE :: 53;

SO_COOKIE :: 57;

SO_DEBUG :: 1;

SO_DETACH_BPF :: SO_DETACH_FILTER;

SO_DETACH_FILTER :: 27;

SO_DETACH_REUSEPORT_BPF :: 68;

SO_DOMAIN :: 39;

SO_DONTROUTE :: 5;

SO_ERROR :: 4;

SO_GET_FILTER :: SO_ATTACH_FILTER;

SO_INCOMING_CPU :: 49;

SO_INCOMING_NAPI_ID :: 56;

SO_KEEPALIVE :: 9;

SO_LINGER :: 13;

SO_LOCK_FILTER :: 44;

SO_MARK :: 36;

SO_MAX_PACING_RATE :: 47;

SO_MEMINFO :: 55;

SO_NO_CHECK :: 11;

SO_NOFCS :: 43;

SO_OOBINLINE :: 10;

#if ARCHITECTURE == .POWERPC64 {
    SO_PASSCRED :: 20;
} else {
    SO_PASSCRED :: 16;
}

SO_PASSSEC :: 34;

SO_PEEK_OFF :: 42;

#if ARCHITECTURE == .POWERPC64 {
    SO_PEERCRED :: 21;
} else {
    SO_PEERCRED :: 17;
}

SO_PEERGROUPS :: 59;

SO_PEERNAME :: 28;

SO_PEERSEC :: 31;

SO_PRIORITY :: 12;

SO_PROTOCOL :: 38;

SO_RCVBUF :: 8;

SO_RCVBUFFORCE :: 33;

#if ARCHITECTURE == .POWERPC64 {
    SO_RCVLOWAT :: 16;
} else {
    SO_RCVLOWAT :: 18;
}

SO_RCVTIMEO :: SO_RCVTIMEO_OLD;

SO_RCVTIMEO_NEW :: 66;

#if ARCHITECTURE == .POWERPC64 {
    SO_RCVTIMEO_OLD :: 18;
} else {
    SO_RCVTIMEO_OLD :: 20;
}

SO_REUSEADDR :: 2;

SO_REUSEPORT :: 15;

SO_RXQ_OVFL :: 40;

SO_SECURITY_AUTHENTICATION :: 22;

SO_SECURITY_ENCRYPTION_NETWORK :: 24;

SO_SECURITY_ENCRYPTION_TRANSPORT :: 23;

SO_SELECT_ERR_QUEUE :: 45;

SO_SNDBUF :: 7;

SO_SNDBUFFORCE :: 32;

#if ARCHITECTURE == .POWERPC64 {
    SO_SNDLOWAT :: 17;
} else {
    SO_SNDLOWAT :: 19;
}

SO_SNDTIMEO :: SO_SNDTIMEO_OLD;

SO_SNDTIMEO_NEW :: 67;

#if ARCHITECTURE == .POWERPC64 {
    SO_SNDTIMEO_OLD :: 19;
} else {
    SO_SNDTIMEO_OLD :: 21;
}

SO_TIMESTAMP :: SO_TIMESTAMP_OLD;

SO_TIMESTAMP_NEW :: 63;

SO_TIMESTAMP_OLD :: 29;

SO_TIMESTAMPING :: SO_TIMESTAMPING_OLD;

SO_TIMESTAMPING_NEW :: 65;

SO_TIMESTAMPING_OLD :: 37;

SO_TIMESTAMPNS :: SO_TIMESTAMPNS_OLD;

SO_TIMESTAMPNS_NEW :: 64;

SO_TIMESTAMPNS_OLD :: 35;

SO_TXTIME :: 61;

SO_TYPE :: 3;

SO_WIFI_STATUS :: 41;

SO_ZEROCOPY :: 60;

socklen_t :: u32;

SOL_AAL :: 265;

SOL_ALG :: 279;

SOL_ATM :: 264;

SOL_BLUETOOTH :: 274;

SOL_CAIF :: 278;

SOL_DCCP :: 269;

SOL_DECNET :: 261;

SOL_ICMPV6 :: 58;

SOL_IP :: 0;

SOL_IPV6 :: 41;

SOL_IRDA :: 266;

SOL_IUCV :: 277;

SOL_KCM :: 281;

SOL_LLC :: 268;

SOL_NETBEUI :: 267;

SOL_NETLINK :: 270;

SOL_NFC :: 280;

SOL_PACKET :: 263;

SOL_PNPIPE :: 275;

SOL_PPPOL2TP :: 273;

SOL_RAW :: 255;

SOL_RDS :: 276;

SOL_RXRPC :: 272;

SOL_SOCKET :: 1;

SOL_TCP :: 6;

SOL_TIPC :: 271;

SOL_TLS :: 282;

SOL_X25 :: 262;

SOL_XDP :: 283;

SOMAXCONN :: 4096;

TCP_CC_INFO :: 26;

TCP_CM_INQ :: TCP_INQ;

TCP_CONGESTION :: 13;

TCP_COOKIE_IN_ALWAYS :: 1 << 0;

TCP_COOKIE_MAX :: 16;

TCP_COOKIE_MIN :: 8;

TCP_COOKIE_OUT_NEVER :: 1 << 1;

TCP_COOKIE_PAIR_SIZE :: 2 * TCP_COOKIE_MAX;

TCP_COOKIE_TRANSACTIONS :: 15;

TCP_CORK :: 3;

TCP_DEFER_ACCEPT :: 9;

TCP_FASTOPEN :: 23;

TCP_FASTOPEN_CONNECT :: 30;

TCP_FASTOPEN_KEY :: 33;

TCP_FASTOPEN_NO_COOKIE :: 34;

TCP_INFO :: 11;

TCP_INQ :: 36;

TCP_KEEPCNT :: 6;

TCP_KEEPIDLE :: 4;

TCP_KEEPINTVL :: 5;

TCP_LINGER2 :: 8;

TCP_MAX_WINSHIFT :: 14;

TCP_MAXSEG :: 2;

TCP_MAXWIN :: 65535;

TCP_MD5SIG :: 14;

TCP_MD5SIG_EXT :: 32;

TCP_MD5SIG_FLAG_PREFIX :: 1;

TCP_MD5SIG_MAXKEYLEN :: 80;

TCP_MSS :: 512;

TCP_MSS_DEFAULT :: 536;

TCP_MSS_DESIRED :: 1220;

TCP_NODELAY :: 1;

TCP_NOTSENT_LOWAT :: 25;

TCP_QUEUE_SEQ :: 21;

TCP_QUICKACK :: 12;

TCP_REPAIR :: 19;

TCP_REPAIR_OFF :: 0;

TCP_REPAIR_OFF_NO_WP :: -1;

TCP_REPAIR_ON :: 1;

TCP_REPAIR_OPTIONS :: 22;

TCP_REPAIR_QUEUE :: 20;

TCP_REPAIR_WINDOW :: 29;

TCP_S_DATA_IN :: 1 << 2;

TCP_S_DATA_OUT :: 1 << 3;

TCP_SAVE_SYN :: 27;

TCP_SAVED_SYN :: 28;

tcp_seq :: u32;

TCP_SYNCNT :: 7;

TCP_THIN_DUPACK :: 17;

TCP_THIN_LINEAR_TIMEOUTS :: 16;

TCP_TIMESTAMP :: 24;

TCP_TX_DELAY :: 37;

TCP_ULP :: 31;

TCP_USER_TIMEOUT :: 18;

TCP_WINDOW_CLAMP :: 10;

TCP_ZEROCOPY_RECEIVE :: 35;

TCPI_OPT_ECN :: 8;

TCPI_OPT_ECN_SEEN :: 16;

TCPI_OPT_SACK :: 2;

TCPI_OPT_SYN_DATA :: 32;

TCPI_OPT_TIMESTAMPS :: 1;

TCPI_OPT_WSCALE :: 4;

TCPOLEN_MAXSEG :: 4;

TCPOLEN_SACK_PERMITTED :: 2;

TCPOLEN_TIMESTAMP :: 10;

TCPOLEN_TSTAMP_APPA :: TCPOLEN_TIMESTAMP + 2;

TCPOLEN_WINDOW :: 3;

TCPOPT_EOL :: 0;

TCPOPT_MAXSEG :: 2;

TCPOPT_NOP :: 1;

TCPOPT_SACK :: 5;

TCPOPT_SACK_PERMITTED :: 4;

TCPOPT_TIMESTAMP :: 8;

TCPOPT_TSTAMP_HDR :: TCPOPT_NOP << 24 | TCPOPT_NOP << 16 | TCPOPT_TIMESTAMP << 8 | TCPOLEN_TIMESTAMP;

TCPOPT_WINDOW :: 3;

TH_ACK :: 0x10;

TH_FIN :: 0x01;

TH_PUSH :: 0x08;

TH_RST :: 0x04;

TH_SYN :: 0x02;

TH_URG :: 0x20;

TRY_AGAIN :: 2;
