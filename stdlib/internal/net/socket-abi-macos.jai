// Native socket declarations for macos.
#scope_file
#import "internal/bindings/posix/types";
Posix_Api_Sockets :: #import "internal/bindings/posix/sockets";
Posix_Api_Types :: #import "internal/bindings/posix/types";

libc :: #system_library "libc"; @native(external)
#scope_export

__msfilterreq :: Posix_Api_Sockets.__msfilterreq;

addrinfo :: Posix_Api_Sockets.addrinfo;

AI :: Posix_Api_Sockets.AI;

cmsghdr :: struct {
    cmsg_len: socklen_t;
    cmsg_level: s32;
    cmsg_type: s32;
}

fd_set :: Posix_Api_Types.fd_set;

group_req :: Posix_Api_Sockets.group_req;

group_source_req :: Posix_Api_Sockets.group_source_req;

hostent :: Posix_Api_Sockets.hostent;

if_clonereq :: Posix_Api_Sockets.if_clonereq;

if_data :: Posix_Api_Sockets.if_data;

if_data64 :: Posix_Api_Sockets.if_data64;

if_msghdr :: Posix_Api_Sockets.if_msghdr;

if_msghdr2 :: Posix_Api_Sockets.if_msghdr2;

if_nameindex :: Posix_Api_Sockets.if_nameindex;

ifa_msghdr :: Posix_Api_Sockets.ifa_msghdr;

ifaddrs :: Posix_Api_Sockets.ifaddrs;

ifaliasreq :: Posix_Api_Sockets.ifaliasreq;

ifconf :: Posix_Api_Sockets.ifconf;

ifdevmtu :: Posix_Api_Sockets.ifdevmtu;

ifdrv :: Posix_Api_Sockets.ifdrv;

IFF :: Posix_Api_Sockets.IFF;

ifkpi :: Posix_Api_Sockets.ifkpi;

ifma_msghdr :: Posix_Api_Sockets.ifma_msghdr;

ifma_msghdr2 :: Posix_Api_Sockets.ifma_msghdr2;

ifmaddrs :: Posix_Api_Sockets.ifmaddrs;

ifmediareq :: Posix_Api_Sockets.ifmediareq;

ifqueue :: Posix_Api_Sockets.ifqueue;

ifreq :: struct {
    ifr_name: [16] u8;
    ifr_ifru: struct {
        ifru_addr: sockaddr;

        #overlay (ifru_addr) ifru_dstaddr: sockaddr;
        #overlay (ifru_addr) ifru_broadaddr: sockaddr;
        #overlay (ifru_addr) ifru_flags: s16;
        #overlay (ifru_addr) ifru_metric: s32;
        #overlay (ifru_addr) ifru_mtu: s32;
        #overlay (ifru_addr) ifru_phys: s32;
        #overlay (ifru_addr) ifru_media: s32;
        #overlay (ifru_addr) ifru_intval: s32;
        #overlay (ifru_addr) ifru_data: *u8;
        #overlay (ifru_addr) ifru_devmtu: ifdevmtu;
        #overlay (ifru_addr) ifru_kpi: ifkpi;
        #overlay (ifru_addr) ifru_wake_flags: u32;
        #overlay (ifru_addr) ifru_route_refcnt: u32;
        #overlay (ifru_addr) ifru_cap: [2] s32;
        #overlay (ifru_addr) ifru_functional_type: u32;
    };
}

ifstat :: Posix_Api_Sockets.ifstat;

in6_addr :: Posix_Api_Sockets.in6_addr;

in6_pktinfo :: Posix_Api_Sockets.in6_pktinfo;

in_pktinfo :: Posix_Api_Sockets.in_pktinfo;

ip6_mtuinfo :: Posix_Api_Sockets.ip6_mtuinfo;

ip_mreq :: Posix_Api_Sockets.ip_mreq;

ip_mreq_source :: Posix_Api_Sockets.ip_mreq_source;

ip_mreqn :: Posix_Api_Sockets.ip_mreqn;

ip_opts :: Posix_Api_Sockets.ip_opts;

IPPROTO :: Posix_Api_Sockets.IPPROTO;

ipv6_mreq :: Posix_Api_Sockets.ipv6_mreq;

kev_dl_proto_data :: Posix_Api_Sockets.kev_dl_proto_data;

linger :: Posix_Api_Sockets.linger;

MSG :: Posix_Api_Sockets.MSG;

msghdr :: struct {
    msg_name: *void;
    msg_namelen: socklen_t;
    msg_iov: *iovec;
    msg_iovlen: s32;
    msg_control: *void;
    msg_controllen: socklen_t;
    msg_flags: s32;
}

net_event_data :: Posix_Api_Sockets.net_event_data;

netent :: Posix_Api_Sockets.netent;

protoent :: Posix_Api_Sockets.protoent;

rpcent :: Posix_Api_Sockets.rpcent;

rslvmulti_req :: Posix_Api_Sockets.rslvmulti_req;

sa_endpoints :: Posix_Api_Sockets.sa_endpoints;

SCM :: Posix_Api_Sockets.SCM;

servent :: Posix_Api_Sockets.servent;

sf_hdtr :: Posix_Api_Sockets.sf_hdtr;

SHUT :: Posix_Api_Sockets.SHUT;

so_np_extensions :: Posix_Api_Sockets.so_np_extensions;

SOCK :: Posix_Api_Sockets.SOCK;

sockaddr :: Posix_Api_Sockets.sockaddr;

sockaddr_in :: Posix_Api_Sockets.sockaddr_in;

sockaddr_in6 :: Posix_Api_Sockets.sockaddr_in6;

sockaddr_storage :: Posix_Api_Sockets.sockaddr_storage;

sockproto :: Posix_Api_Sockets.sockproto;

tcp_connection_info :: struct {
    tcpi_state: u8;
    tcpi_snd_wscale: u8;
    tcpi_rcv_wscale: u8;
    __pad1: u8;
    tcpi_options: u32;

    tcpi_flags: u32;

    tcpi_rto: u32;
    tcpi_maxseg: u32;
    tcpi_snd_ssthresh: u32;
    tcpi_snd_cwnd: u32;
    tcpi_snd_wnd: u32;
    tcpi_snd_sbbytes: u32;
    tcpi_rcv_wnd: u32;
    tcpi_rttcur: u32;
    tcpi_srtt: u32;
    tcpi_rttvar: u32;

    __bitfield: u32;

    tcpi_txpackets: u64;
    tcpi_txbytes: u64;
    tcpi_txretransmitbytes: u64;
    tcpi_rxpackets: u64;
    tcpi_rxbytes: u64;
    tcpi_rxoutoforderbytes: u64;
    tcpi_txretransmitpackets: u64;
}

tcphdr :: Posix_Api_Sockets.tcphdr;

timeval32 :: Posix_Api_Types.timeval32;

accept :: (unknown0: s32, unknown1: *sockaddr, unknown2: *socklen_t) -> s32 #foreign libc;

addr2ascii :: (unknown0: s32, unknown1: *void, unknown2: s32, unknown3: *u8) -> *u8 #foreign libc;

ascii2addr :: (unknown0: s32, unknown1: *u8, unknown2: *void) -> s32 #foreign libc;

bind :: (unknown0: s32, unknown1: *sockaddr, unknown2: socklen_t) -> s32 #foreign libc;

bindresvport :: (unknown0: s32, unknown1: *sockaddr_in) -> s32 #foreign libc;

bindresvport_sa :: (unknown0: s32, unknown1: *sockaddr) -> s32 #foreign libc;

connect :: (unknown0: s32, unknown1: *sockaddr, unknown2: socklen_t) -> s32 #foreign libc;

connectx :: (unknown0: s32, unknown1: *sa_endpoints_t, unknown2: sae_associd_t, unknown3: u32, unknown4: *iovec, unknown5: u32, unknown6: *u64, unknown7: *sae_connid_t) -> s32 #foreign libc;

disconnectx :: (unknown0: s32, unknown1: sae_associd_t, unknown2: sae_connid_t) -> s32 #foreign libc;

endhostent :: () -> void #foreign libc;

endnetent :: () -> void #foreign libc;

endnetgrent :: () -> void #foreign libc;

endprotoent :: () -> void #foreign libc;

endrpcent :: () -> void #foreign libc;

endservent :: () -> void #foreign libc;

freeaddrinfo :: (unknown0: *addrinfo) -> void #foreign libc; @FreesArgument

freehostent :: (unknown0: *hostent) -> void #foreign libc;

freeifaddrs :: (unknown0: *ifaddrs) -> void #foreign libc;

freeifmaddrs :: (unknown0: *ifmaddrs) -> void #foreign libc;

gai_strerror :: (unknown0: s32) -> *u8 #foreign libc;

getaddrinfo :: (unknown0: *u8, unknown1: *u8, unknown2: *addrinfo, unknown3: **addrinfo) -> s32 #foreign libc;

gethostbyaddr :: (unknown0: *void, unknown1: socklen_t, unknown2: s32) -> *hostent #foreign libc;

gethostbyname :: (unknown0: *u8) -> *hostent #foreign libc;

gethostbyname2 :: (unknown0: *u8, unknown1: s32) -> *hostent #foreign libc;

gethostent :: () -> *hostent #foreign libc;

getifaddrs :: (unknown0: **ifaddrs) -> s32 #foreign libc;

getifmaddrs :: (unknown0: **ifmaddrs) -> s32 #foreign libc;

getipnodebyaddr :: (unknown0: *void, unknown1: u64, unknown2: s32, unknown3: *s32) -> *hostent #foreign libc;

getipnodebyname :: (unknown0: *u8, unknown1: s32, unknown2: s32, unknown3: *s32) -> *hostent #foreign libc;

getnameinfo :: (unknown0: *sockaddr, unknown1: socklen_t, unknown2: *u8, unknown3: socklen_t, unknown4: *u8, unknown5: socklen_t, unknown6: s32) -> s32 #foreign libc;

getnetbyaddr :: (unknown0: u32, unknown1: s32) -> *netent #foreign libc;

getnetbyname :: (unknown0: *u8) -> *netent #foreign libc;

getnetent :: () -> *netent #foreign libc;

getnetgrent :: (unknown0: **u8, unknown1: **u8, unknown2: **u8) -> s32 #foreign libc;

getpeername :: (unknown0: s32, unknown1: *sockaddr, unknown2: *socklen_t) -> s32 #foreign libc;

getprotobyname :: (unknown0: *u8) -> *protoent #foreign libc;

getprotobynumber :: (unknown0: s32) -> *protoent #foreign libc;

getprotoent :: () -> *protoent #foreign libc;

getrpcbyname :: (name: *u8) -> *rpcent #foreign libc;

getrpcbynumber :: (number: s32) -> *rpcent #foreign libc;

getrpcent :: () -> *rpcent #foreign libc;

getservbyname :: (unknown0: *u8, unknown1: *u8) -> *servent #foreign libc;

getservbyport :: (unknown0: s32, unknown1: *u8) -> *servent #foreign libc;

getservent :: () -> *servent #foreign libc;

getsockname :: (unknown0: s32, unknown1: *sockaddr, unknown2: *socklen_t) -> s32 #foreign libc;

getsockopt :: (unknown0: s32, unknown1: s32, unknown2: s32, unknown3: *void, unknown4: *socklen_t) -> s32 #foreign libc;

h_errno: s32 #elsewhere libc;

herror :: (unknown0: *u8) -> void #foreign libc;

hstrerror :: (unknown0: s32) -> *u8 #foreign libc;

htonl :: (hostlong: u32) -> u32 #foreign libc;

htons :: (hostshort: u16) -> u16 #foreign libc;

if_freenameindex :: (unknown0: *if_nameindex) -> void #foreign libc;

if_indextoname :: (unknown0: u32, unknown1: *u8) -> *u8 #foreign libc;

if_nameindex_ :: () -> *if_nameindex #foreign libc "if_nameindex";

if_nametoindex :: (unknown0: *u8) -> u32 #foreign libc;

in6addr_any: in6_addr #elsewhere libc;

in6addr_linklocal_allnodes: in6_addr #elsewhere libc;

in6addr_linklocal_allrouters: in6_addr #elsewhere libc;

in6addr_loopback: in6_addr #elsewhere libc;

in6addr_nodelocal_allnodes: in6_addr #elsewhere libc;

inet6_opt_append :: (unknown0: *void, unknown1: socklen_t, unknown2: s32, unknown3: u8, unknown4: socklen_t, unknown5: u8, unknown6: **void) -> s32 #foreign libc;

inet6_opt_find :: (unknown0: *void, unknown1: socklen_t, unknown2: s32, unknown3: u8, unknown4: *socklen_t, unknown5: **void) -> s32 #foreign libc;

inet6_opt_finish :: (unknown0: *void, unknown1: socklen_t, unknown2: s32) -> s32 #foreign libc;

inet6_opt_get_val :: (unknown0: *void, unknown1: s32, unknown2: *void, unknown3: socklen_t) -> s32 #foreign libc;

inet6_opt_init :: (unknown0: *void, unknown1: socklen_t) -> s32 #foreign libc;

inet6_opt_next :: (unknown0: *void, unknown1: socklen_t, unknown2: s32, unknown3: *u8, unknown4: *socklen_t, unknown5: **void) -> s32 #foreign libc;

inet6_opt_set_val :: (unknown0: *void, unknown1: s32, unknown2: *void, unknown3: socklen_t) -> s32 #foreign libc;

inet6_option_alloc :: (unknown0: *cmsghdr, unknown1: s32, unknown2: s32, unknown3: s32) -> *u8 #foreign libc;

inet6_option_append :: (unknown0: *cmsghdr, unknown1: *u8, unknown2: s32, unknown3: s32) -> s32 #foreign libc;

inet6_option_find :: (unknown0: *cmsghdr, unknown1: **u8, unknown2: s32) -> s32 #foreign libc;

inet6_option_init :: (unknown0: *void, unknown1: **cmsghdr, unknown2: s32) -> s32 #foreign libc;

inet6_option_next :: (unknown0: *cmsghdr, unknown1: **u8) -> s32 #foreign libc;

inet6_option_space :: (unknown0: s32) -> s32 #foreign libc;

inet6_rth_add :: (unknown0: *void, unknown1: *in6_addr) -> s32 #foreign libc;

inet6_rth_getaddr :: (unknown0: *void, unknown1: s32) -> *in6_addr #foreign libc;

inet6_rth_init :: (unknown0: *void, unknown1: socklen_t, unknown2: s32, unknown3: s32) -> *void #foreign libc;

inet6_rth_reverse :: (unknown0: *void, unknown1: *void) -> s32 #foreign libc;

inet6_rth_segments :: (unknown0: *void) -> s32 #foreign libc;

inet6_rth_space :: (unknown0: s32, unknown1: s32) -> socklen_t #foreign libc;

inet6_rthdr_add :: (unknown0: *cmsghdr, unknown1: *in6_addr, unknown2: u32) -> s32 #foreign libc;

inet6_rthdr_getaddr :: (unknown0: *cmsghdr, unknown1: s32) -> *in6_addr #foreign libc;

inet6_rthdr_getflags :: (unknown0: *cmsghdr, unknown1: s32) -> s32 #foreign libc;

inet6_rthdr_init :: (unknown0: *void, unknown1: s32) -> *cmsghdr #foreign libc;

inet6_rthdr_lasthop :: (unknown0: *cmsghdr, unknown1: u32) -> s32 #foreign libc;

inet6_rthdr_segments :: (unknown0: *cmsghdr) -> s32 #foreign libc;

inet6_rthdr_space :: (unknown0: s32, unknown1: s32) -> u64 #foreign libc;

inet_addr :: (unknown0: *u8) -> in_addr_t #foreign libc;

inet_aton :: (unknown0: *u8, unknown1: *in_addr) -> s32 #foreign libc;

inet_lnaof :: (unknown0: in_addr) -> in_addr_t #foreign libc;

inet_makeaddr :: (unknown0: in_addr_t, unknown1: in_addr_t) -> in_addr #foreign libc;

inet_net_ntop :: (unknown0: s32, unknown1: *void, unknown2: s32, unknown3: *u8, unknown4: u64) -> *u8 #foreign libc;

inet_net_pton :: (unknown0: s32, unknown1: *u8, unknown2: *void, unknown3: u64) -> s32 #foreign libc;

inet_neta :: (unknown0: in_addr_t, unknown1: *u8, unknown2: u64) -> *u8 #foreign libc;

inet_netof :: (unknown0: in_addr) -> in_addr_t #foreign libc;

inet_network :: (unknown0: *u8) -> in_addr_t #foreign libc;

inet_nsap_addr :: (unknown0: *u8, unknown1: *u8, unknown2: s32) -> u32 #foreign libc;

inet_nsap_ntoa :: (unknown0: s32, unknown1: *u8, unknown2: *u8) -> *u8 #foreign libc;

inet_ntoa :: (unknown0: in_addr) -> *u8 #foreign libc;

inet_ntop :: (unknown0: s32, unknown1: *void, unknown2: *u8, unknown3: socklen_t) -> *u8 #foreign libc;

inet_pton :: (unknown0: s32, unknown1: *u8, unknown2: *void) -> s32 #foreign libc;

innetgr :: (unknown0: *u8, unknown1: *u8, unknown2: *u8, unknown3: *u8) -> s32 #foreign libc;

listen :: (unknown0: s32, unknown1: s32) -> s32 #foreign libc;

ntohl :: (netlong: u32) -> u32 #foreign libc;

ntohs :: (netshort: u16) -> u16 #foreign libc;

recv :: (unknown0: s32, unknown1: *void, unknown2: u64, unknown3: MSG) -> s64 #foreign libc;

recvfrom :: (unknown0: s32, unknown1: *void, unknown2: u64, unknown3: MSG, unknown4: *sockaddr, unknown5: *socklen_t) -> s64 #foreign libc;

recvmsg :: (unknown0: s32, unknown1: *msghdr, unknown2: MSG) -> s64 #foreign libc;

select :: Posix_Api_Types.select;

send :: (unknown0: s32, unknown1: *void, unknown2: u64, unknown3: MSG) -> s64 #foreign libc;

sendfile :: (unknown0: s32, unknown1: s32, unknown2: s64, unknown3: *s64, unknown4: *sf_hdtr, unknown5: s32) -> s32 #foreign libc;

sendmsg :: (unknown0: s32, unknown1: *msghdr, unknown2: MSG) -> s64 #foreign libc;

sendto :: (unknown0: s32, unknown1: *void, unknown2: u64, unknown3: MSG, unknown4: *sockaddr, unknown5: socklen_t) -> s64 #foreign libc;

sethostent :: (unknown0: s32) -> void #foreign libc;

setnetent :: (unknown0: s32) -> void #foreign libc;

setnetgrent :: (unknown0: *u8) -> void #foreign libc;

setprotoent :: (unknown0: s32) -> void #foreign libc;

setrpcent :: (stayopen: s32) -> void #foreign libc;

setservent :: (unknown0: s32) -> void #foreign libc;

setsockopt :: (unknown0: s32, unknown1: s32, unknown2: s32, unknown3: *void, unknown4: socklen_t) -> s32 #foreign libc;

shutdown :: (unknown0: s32, unknown1: SHUT) -> s32 #foreign libc;

sockatmark :: (unknown0: s32) -> s32 #foreign libc;

socket :: (unknown0: s32, unknown1: SOCK, unknown2: IPPROTO) -> s32 #foreign libc;

socketpair :: (unknown0: s32, unknown1: SOCK, unknown2: IPPROTO, unknown3: *[2] s32) -> s32 #foreign libc;

__DARWIN_IPPORT_RESERVED :: 1024;

__IPV6_ADDR_SCOPE_GLOBAL :: 0x0e;

__IPV6_ADDR_SCOPE_INTFACELOCAL :: 0x01;

__IPV6_ADDR_SCOPE_LINKLOCAL :: 0x02;

__IPV6_ADDR_SCOPE_NODELOCAL :: 0x01;

__IPV6_ADDR_SCOPE_ORGLOCAL :: 0x08;

__IPV6_ADDR_SCOPE_SITELOCAL :: 0x05;

__KAME_VERSION :: "2009/apple-darwin";

_PATH_HEQUIV :: "/etc/hosts.equiv";

_PATH_HOSTS :: "/etc/hosts";

_PATH_NETWORKS :: "/etc/networks";

_PATH_PROTOCOLS :: "/etc/protocols";

_PATH_SERVICES :: "/etc/services";

_SS_MAXSIZE :: 128;

AF_APPLETALK :: 16;

AF_CCITT :: 10;

AF_CHAOS :: 5;

AF_CNT :: 21;

AF_COIP :: 20;

AF_DATAKIT :: 9;

AF_DECnet :: 12;

AF_DLI :: 13;

AF_E164 :: AF_ISDN;

AF_ECMA :: 8;

AF_HYLINK :: 15;

AF_IEEE80211 :: 37;

AF_IMPLINK :: 3;

AF_INET :: 2;

AF_INET6 :: 30;

AF_IPX :: 23;

AF_ISDN :: 28;

AF_ISO :: 7;

AF_LAT :: 14;

AF_LINK :: 18;

AF_LOCAL :: AF_UNIX;

AF_MAX :: 40;

AF_NATM :: 31;

AF_NDRV :: 27;

AF_NETBIOS :: 33;

AF_NS :: 6;

AF_OSI :: AF_ISO;

AF_PPP :: 34;

AF_PUP :: 4;

AF_RESERVED_36 :: 36;

AF_ROUTE :: 17;

AF_SIP :: 24;

AF_SNA :: 11;

AF_SYSTEM :: 32;

AF_UNIX :: 1;

AF_UNSPEC :: 0;

AF_UTUN :: 38;

APPLE_IF_FAM_BOND :: 14;

APPLE_IF_FAM_DISC :: 8;

APPLE_IF_FAM_ETHERNET :: 2;

APPLE_IF_FAM_FAITH :: 11;

APPLE_IF_FAM_FIREWIRE :: 13;

APPLE_IF_FAM_GIF :: 10;

APPLE_IF_FAM_LOOPBACK :: 1;

APPLE_IF_FAM_MDECAP :: 9;

APPLE_IF_FAM_PPP :: 6;

APPLE_IF_FAM_PVC :: 7;

APPLE_IF_FAM_SLIP :: 3;

APPLE_IF_FAM_STF :: 12;

APPLE_IF_FAM_TUN :: 4;

APPLE_IF_FAM_VLAN :: 5;

CONNECT_DATA_AUTHENTICATED :: 0x4;

CONNECT_DATA_IDEMPOTENT :: 0x2;

CONNECT_RESUME_ON_READ_WRITE :: 0x1;

EAI_ADDRFAMILY :: 1;

EAI_AGAIN :: 2;

EAI_BADFLAGS :: 3;

EAI_BADHINTS :: 12;

EAI_FAIL :: 4;

EAI_FAMILY :: 5;

EAI_MAX :: 15;

EAI_MEMORY :: 6;

EAI_NODATA :: 7;

EAI_NONAME :: 8;

EAI_OVERFLOW :: 14;

EAI_PROTOCOL :: 13;

EAI_SERVICE :: 9;

EAI_SOCKTYPE :: 10;

EAI_SYSTEM :: 11;

fd_mask :: Posix_Api_Types.fd_mask;

HOST_NOT_FOUND :: 1;

ICMP6_FILTER :: 18;

ICMPV6CTL_ND6_ONLINKNSRFC4861 :: 50;

IF_DATA_TIMEVAL :: timeval32;

IF_MAXMTU :: 65535;

IF_MINMTU :: 72;

IF_NAMESIZE :: 16;

IF_WAKE_ON_MAGIC_PACKET :: 0x01;

IFCAP_AV :: 0x00100;

IFCAP_CSUM_PARTIAL :: 0x02000;

IFCAP_CSUM_ZERO_INVERT :: 0x04000;

IFCAP_HW_TIMESTAMP :: 0x00800;

IFCAP_HWCSUM :: IFCAP_RXCSUM | IFCAP_TXCSUM;

IFCAP_JUMBO_MTU :: 0x00010;

IFCAP_LRO :: 0x00080;

IFCAP_RXCSUM :: 0x00001;

IFCAP_SKYWALK :: 0x00400;

IFCAP_SW_TIMESTAMP :: 0x01000;

IFCAP_TSO :: IFCAP_TSO4 | IFCAP_TSO6;

IFCAP_TSO4 :: 0x00020;

IFCAP_TSO6 :: 0x00040;

IFCAP_TXCSUM :: 0x00002;

IFCAP_TXSTATUS :: 0x00200;

IFCAP_VALID :: IFCAP_HWCSUM | IFCAP_TSO | IFCAP_LRO | IFCAP_VLAN_MTU | IFCAP_VLAN_HWTAGGING | IFCAP_JUMBO_MTU | IFCAP_AV | IFCAP_TXSTATUS | IFCAP_SKYWALK | IFCAP_SW_TIMESTAMP | IFCAP_HW_TIMESTAMP | IFCAP_CSUM_PARTIAL | IFCAP_CSUM_ZERO_INVERT;

IFCAP_VLAN_HWTAGGING :: 0x00008;

IFCAP_VLAN_MTU :: 0x00004;

IFNAMSIZ :: 16;

IFNET_SLOWHZ :: 1;

IFQ_MAXLEN :: 128;

IFQ_TARGET_DELAY :: 10 * 1000 * 1000;

IFQ_UPDATE_INTERVAL :: 100 * 1000 * 1000;

IFRTYPE_FUNCTIONAL_CELLULAR :: 5;

IFRTYPE_FUNCTIONAL_INTCOPROC :: 6;

IFRTYPE_FUNCTIONAL_LAST :: 6;

IFRTYPE_FUNCTIONAL_LOOPBACK :: 1;

IFRTYPE_FUNCTIONAL_UNKNOWN :: 0;

IFRTYPE_FUNCTIONAL_WIFI_AWDL :: 4;

IFRTYPE_FUNCTIONAL_WIFI_INFRA :: 3;

IFRTYPE_FUNCTIONAL_WIRED :: 2;

IFSTATMAX :: 800;

in_addr_t :: Posix_Api_Types.in_addr_t;

in_addr :: Posix_Api_Sockets.in_addr;

IN_CLASSA_HOST :: 0x00ffffff;

IN_CLASSA_MAX :: 128;

IN_CLASSA_NET :: 0xff000000;

IN_CLASSA_NSHIFT :: 24;

IN_CLASSB_HOST :: 0x0000ffff;

IN_CLASSB_MAX :: 65536;

IN_CLASSB_NET :: 0xffff0000;

IN_CLASSB_NSHIFT :: 16;

IN_CLASSC_HOST :: 0x000000ff;

IN_CLASSC_NET :: 0xffffff00;

IN_CLASSC_NSHIFT :: 8;

IN_CLASSD_HOST :: 0x0fffffff;

IN_CLASSD_NET :: 0xf0000000;

IN_CLASSD_NSHIFT :: 28;

IN_LINKLOCALNETNUM :: cast(u32) 0xA9FE0000;

IN_LOOPBACKNET :: 127;

in_port_t :: Posix_Api_Types.in_port_t;

INADDR_ALLHOSTS_GROUP :: cast(u32) 0xe0000001;

INADDR_ALLMDNS_GROUP :: cast(u32) 0xe00000fb;

INADDR_ALLRPTS_GROUP :: cast(u32) 0xe0000016;

INADDR_ALLRTRS_GROUP :: cast(u32) 0xe0000002;

INADDR_ANY :: cast(u32) 0x00000000;

INADDR_BROADCAST :: cast(u32) 0xffffffff;

INADDR_CARP_GROUP :: cast(u32) 0xe0000012;

INADDR_LOOPBACK :: cast(u32) 0x7f000001;

INADDR_MAX_LOCAL_GROUP :: cast(u32) 0xe00000ff;

INADDR_NONE :: 0xffffffff;

INADDR_PFSYNC_GROUP :: cast(u32) 0xe00000f0;

INADDR_UNSPEC_GROUP :: cast(u32) 0xe0000000;

INET6_ADDRSTRLEN :: 46;

INET_ADDRSTRLEN :: 16;

IP_ADD_MEMBERSHIP :: 12;

IP_ADD_SOURCE_MEMBERSHIP :: 70;

IP_BLOCK_SOURCE :: 72;

IP_BOUND_IF :: 25;

IP_DEFAULT_MULTICAST_LOOP :: 1;

IP_DEFAULT_MULTICAST_TTL :: 1;

IP_DROP_MEMBERSHIP :: 13;

IP_DROP_SOURCE_MEMBERSHIP :: 71;

IP_DUMMYNET_CONFIGURE :: 60;

IP_DUMMYNET_DEL :: 61;

IP_DUMMYNET_FLUSH :: 62;

IP_DUMMYNET_GET :: 64;

IP_FAITH :: 22;

IP_FW_ADD :: 40;

IP_FW_DEL :: 41;

IP_FW_FLUSH :: 42;

IP_FW_GET :: 44;

IP_FW_RESETLOG :: 45;

IP_FW_ZERO :: 43;

IP_HDRINCL :: 2;

IP_IPSEC_POLICY :: 21;

IP_MAX_GROUP_SRC_FILTER :: 512;

IP_MAX_MEMBERSHIPS :: 4095;

IP_MAX_SOCK_MUTE_FILTER :: 128;

IP_MAX_SOCK_SRC_FILTER :: 128;

IP_MIN_MEMBERSHIPS :: 31;

IP_MSFILTER :: 74;

IP_MULTICAST_IF :: 9;

IP_MULTICAST_IFINDEX :: 66;

IP_MULTICAST_LOOP :: 11;

IP_MULTICAST_TTL :: 10;

IP_MULTICAST_VIF :: 14;

IP_NAT__XXX :: 55;

IP_OLD_FW_ADD :: 50;

IP_OLD_FW_DEL :: 51;

IP_OLD_FW_FLUSH :: 52;

IP_OLD_FW_GET :: 54;

IP_OLD_FW_RESETLOG :: 56;

IP_OLD_FW_ZERO :: 53;

IP_OPTIONS :: 1;

IP_PKTINFO :: 26;

IP_PORTRANGE :: 19;

IP_PORTRANGE_DEFAULT :: 0;

IP_PORTRANGE_HIGH :: 1;

IP_PORTRANGE_LOW :: 2;

IP_RECVDSTADDR :: 7;

IP_RECVIF :: 20;

IP_RECVOPTS :: 5;

IP_RECVPKTINFO :: IP_PKTINFO;

IP_RECVRETOPTS :: 6;

IP_RECVTOS :: 27;

IP_RECVTTL :: 24;

IP_RETOPTS :: 8;

IP_RSVP_OFF :: 16;

IP_RSVP_ON :: 15;

IP_RSVP_VIF_OFF :: 18;

IP_RSVP_VIF_ON :: 17;

IP_STRIPHDR :: 23;

IP_TOS :: 3;

IP_TRAFFIC_MGT_BACKGROUND :: 65;

IP_TTL :: 4;

IP_UNBLOCK_SOURCE :: 73;

IPCTL_ACCEPTSOURCEROUTE :: 13;

IPCTL_DEFTTL :: 3;

IPCTL_DIRECTEDBROADCAST :: 9;

IPCTL_FASTFORWARDING :: 14;

IPCTL_FORWARDING :: 1;

IPCTL_GIF_TTL :: 16;

IPCTL_INTRQDROPS :: 11;

IPCTL_INTRQMAXLEN :: 10;

IPCTL_KEEPFAITH :: 15;

IPCTL_MAXID :: 17;

IPCTL_RTEXPIRE :: 5;

IPCTL_RTMAXCACHE :: 7;

IPCTL_RTMINEXPIRE :: 6;

IPCTL_SENDREDIRECTS :: 2;

IPCTL_SOURCEROUTE :: 8;

IPCTL_STATS :: 12;

IPPORT_HIFIRSTAUTO :: 49152;

IPPORT_HILASTAUTO :: 65535;

IPPORT_RESERVED :: __DARWIN_IPPORT_RESERVED;

IPPORT_RESERVEDSTART :: 600;

IPPORT_USERRESERVED :: 5000;

IPV6_2292DSTOPTS :: 23;

IPV6_2292HOPLIMIT :: 20;

IPV6_2292HOPOPTS :: 22;

IPV6_2292NEXTHOP :: 21;

IPV6_2292PKTINFO :: 19;

IPV6_2292PKTOPTIONS :: 25;

IPV6_2292RTHDR :: 24;

IPV6_BINDV6ONLY :: IPV6_V6ONLY;

IPV6_BOUND_IF :: 125;

IPV6_CHECKSUM :: 26;

IPV6_DEFAULT_MULTICAST_HOPS :: 1;

IPV6_DEFAULT_MULTICAST_LOOP :: 1;

IPV6_FAITH :: 29;

IPV6_FW_ADD :: 30;

IPV6_FW_DEL :: 31;

IPV6_FW_FLUSH :: 32;

IPV6_FW_GET :: 34;

IPV6_FW_ZERO :: 33;

IPV6_IPSEC_POLICY :: 28;

IPV6_JOIN_GROUP :: 12;

IPV6_LEAVE_GROUP :: 13;

IPV6_MAX_GROUP_SRC_FILTER :: 512;

IPV6_MAX_MEMBERSHIPS :: 4095;

IPV6_MAX_SOCK_SRC_FILTER :: 128;

IPV6_MIN_MEMBERSHIPS :: 31;

IPV6_MULTICAST_HOPS :: 10;

IPV6_MULTICAST_IF :: 9;

IPV6_MULTICAST_LOOP :: 11;

IPV6_PORTRANGE :: 14;

IPV6_PORTRANGE_DEFAULT :: 0;

IPV6_PORTRANGE_HIGH :: 1;

IPV6_PORTRANGE_LOW :: 2;

IPV6_RECVTCLASS :: 35;

IPV6_RTHDR_LOOSE :: 0;

IPV6_RTHDR_STRICT :: 1;

IPV6_RTHDR_TYPE_0 :: 0;

IPV6_SOCKOPT_RESERVED1 :: 3;

IPV6_TCLASS :: 36;

IPV6_UNICAST_HOPS :: 4;

IPV6_V6ONLY :: 27;

IPV6CTL_ACCEPT_RTADV :: 12;

IPV6CTL_ADDRCTLPOLICY :: 38;

IPV6CTL_AUTO_FLOWLABEL :: 17;

IPV6CTL_AUTO_LINKLOCAL :: 35;

IPV6CTL_DAD_COUNT :: 16;

IPV6CTL_DEFHLIM :: 3;

IPV6CTL_DEFMCASTHLIM :: 18;

IPV6CTL_FORWARDING :: 1;

IPV6CTL_FORWSRCRT :: 5;

IPV6CTL_GIF_HLIM :: 19;

IPV6CTL_HDRNESTLIMIT :: 15;

IPV6CTL_KAME_VERSION :: 20;

IPV6CTL_KEEPFAITH :: 13;

IPV6CTL_LOG_INTERVAL :: 14;

IPV6CTL_MAXDYNROUTES :: 49;

IPV6CTL_MAXFRAGPACKETS :: 9;

IPV6CTL_MAXFRAGS :: 41;

IPV6CTL_MAXID :: 51;

IPV6CTL_MAXIFDEFROUTERS :: 48;

IPV6CTL_MAXIFPREFIXES :: 47;

IPV6CTL_MCAST_PMTU :: 44;

IPV6CTL_MRTPROTO :: 8;

IPV6CTL_MRTSTATS :: 7;

IPV6CTL_NEIGHBORGCTHRESH :: 46;

IPV6CTL_PREFER_TEMPADDR :: 37;

IPV6CTL_RIP6STATS :: 36;

IPV6CTL_RR_PRUNE :: 22;

IPV6CTL_RTEXPIRE :: 25;

IPV6CTL_RTMAXCACHE :: 27;

IPV6CTL_RTMINEXPIRE :: 26;

IPV6CTL_SENDREDIRECTS :: 2;

IPV6CTL_SOURCECHECK :: 10;

IPV6CTL_SOURCECHECK_LOGINT :: 11;

IPV6CTL_STATS :: 6;

IPV6CTL_TEMPPLTIME :: 33;

IPV6CTL_TEMPVLTIME :: 34;

IPV6CTL_USE_DEFAULTZONE :: 39;

IPV6CTL_USE_DEPRECATED :: 21;

IPV6CTL_USETEMPADDR :: 32;

IPV6CTL_V6ONLY :: 24;

IPV6PORT_ANONMAX :: 65535;

IPV6PORT_ANONMIN :: 49152;

IPV6PORT_RESERVED :: 1024;

IPV6PORT_RESERVEDMAX :: IPV6PORT_RESERVED - 1;

IPV6PORT_RESERVEDMIN :: 600;

IPV6PROTO_MAXID :: xx IPPROTO.PIM + 1;

MAX_SACK_BLKS :: 6;

MAX_TCPOPTLEN :: 40;

MCAST_BLOCK_SOURCE :: 84;

MCAST_EXCLUDE :: 2;

MCAST_INCLUDE :: 1;

MCAST_JOIN_GROUP :: 80;

MCAST_JOIN_SOURCE_GROUP :: 82;

MCAST_LEAVE_GROUP :: 81;

MCAST_LEAVE_SOURCE_GROUP :: 83;

MCAST_UNBLOCK_SOURCE :: 85;

MCAST_UNDEFINED :: 0;

NET_MAXID :: AF_MAX;

NET_RT_DUMP :: 1;

NET_RT_DUMP2 :: 7;

NET_RT_FLAGS :: 2;

NET_RT_IFLIST :: 3;

NET_RT_IFLIST2 :: 6;

NET_RT_MAXID :: 10;

NET_RT_STAT :: 4;

NET_RT_TRASH :: 5;

NET_SERVICE_TYPE_AV :: 6;

NET_SERVICE_TYPE_BE :: 0;

NET_SERVICE_TYPE_BK :: 1;

NET_SERVICE_TYPE_OAM :: 7;

NET_SERVICE_TYPE_RD :: 8;

NET_SERVICE_TYPE_RV :: 5;

NET_SERVICE_TYPE_SIG :: 2;

NET_SERVICE_TYPE_VI :: 3;

NET_SERVICE_TYPE_VO :: 4;

NETDB_INTERNAL :: -1;

NETDB_SUCCESS :: 0;

NETSVC_MRKNG_LVL_L2 :: 1;

NETSVC_MRKNG_LVL_L3L2_ALL :: 2;

NETSVC_MRKNG_LVL_L3L2_BK :: 3;

NETSVC_MRKNG_UNKNOWN :: 0;

NI_DGRAM :: 0x00000010;

NI_MAXHOST :: 1025;

NI_MAXSERV :: 32;

NI_NAMEREQD :: 0x00000004;

NI_NOFQDN :: 0x00000001;

NI_NUMERICHOST :: 0x00000002;

NI_NUMERICSCOPE :: 0x00000100;

NI_NUMERICSERV :: 0x00000008;

NI_WITHSCOPEID :: 0x00000020;

NO_ADDRESS :: NO_DATA;

NO_DATA :: 4;

NO_RECOVERY :: 3;

PERSIST_TIMEOUT :: 0x40;

PF_APPLETALK :: AF_APPLETALK;

PF_BOND :: cast(u32) 0x626f6e64;

PF_CCITT :: AF_CCITT;

PF_CHAOS :: AF_CHAOS;

PF_CNT :: AF_CNT;

PF_COIP :: AF_COIP;

PF_DATAKIT :: AF_DATAKIT;

PF_DECnet :: AF_DECnet;

PF_DLI :: AF_DLI;

PF_ECMA :: AF_ECMA;

PF_HYLINK :: AF_HYLINK;

PF_IMPLINK :: AF_IMPLINK;

PF_INET :: AF_INET;

PF_INET6 :: AF_INET6;

PF_IPX :: AF_IPX;

PF_ISDN :: AF_ISDN;

PF_ISO :: AF_ISO;

PF_KEY :: pseudo_AF_KEY;

PF_LAT :: AF_LAT;

PF_LINK :: AF_LINK;

PF_LOCAL :: AF_LOCAL;

PF_MAX :: AF_MAX;

PF_NATM :: AF_NATM;

PF_NDRV :: AF_NDRV;

PF_NETBIOS :: AF_NETBIOS;

PF_NS :: AF_NS;

PF_OSI :: AF_ISO;

PF_PIP :: pseudo_AF_PIP;

PF_PPP :: AF_PPP;

PF_PUP :: AF_PUP;

PF_RESERVED_36 :: AF_RESERVED_36;

PF_ROUTE :: AF_ROUTE;

PF_RTIP :: pseudo_AF_RTIP;

PF_SIP :: AF_SIP;

PF_SNA :: AF_SNA;

PF_SYSTEM :: AF_SYSTEM;

PF_UNIX :: PF_LOCAL;

PF_UNSPEC :: AF_UNSPEC;

PF_UTUN :: AF_UTUN;

PF_VLAN :: cast(u32) 0x766c616e;

PF_XTP :: pseudo_AF_XTP;

pseudo_AF_HDRCMPLT :: 35;

pseudo_AF_KEY :: 29;

pseudo_AF_PIP :: 25;

pseudo_AF_RTIP :: 22;

pseudo_AF_XTP :: 19;

sa_endpoints_t :: Posix_Api_Sockets.sa_endpoints_t;

sa_family_t :: Posix_Api_Types.sa_family_t;

SAE_ASSOCID_ALL :: cast,trunc(sae_associd_t) (-1);

SAE_ASSOCID_ANY :: 0;

sae_associd_t :: Posix_Api_Sockets.sae_associd_t;

SAE_CONNID_ALL :: cast,trunc(sae_connid_t) (-1);

SAE_CONNID_ANY :: 0;

sae_connid_t :: Posix_Api_Sockets.sae_connid_t;

SO_ACCEPTCONN :: 0x0002;

SO_BROADCAST :: 0x0020;

SO_DEBUG :: 0x0001;

SO_DONTROUTE :: 0x0010;

SO_DONTTRUNC :: 0x2000;

SO_ERROR :: 0x1007;

SO_KEEPALIVE :: 0x0008;

SO_LABEL :: 0x1010;

SO_LINGER :: 0x0080;

SO_LINGER_SEC :: 0x1080;

SO_NET_SERVICE_TYPE :: 0x1116;

SO_NETSVC_MARKING_LEVEL :: 0x1119;

SO_NKE :: 0x1021;

SO_NOADDRERR :: 0x1023;

SO_NOSIGPIPE :: 0x1022;

SO_NOTIFYCONFLICT :: 0x1026;

SO_NP_EXTENSIONS :: 0x1083;

SO_NREAD :: 0x1020;

SO_NUMRCVPKT :: 0x1112;

SO_NWRITE :: 0x1024;

SO_OOBINLINE :: 0x0100;

SO_PEERLABEL :: 0x1011;

SO_RANDOMPORT :: 0x1082;

SO_RCVBUF :: 0x1002;

SO_RCVLOWAT :: 0x1004;

SO_RCVTIMEO :: 0x1006;

SO_REUSEADDR :: 0x0004;

SO_REUSEPORT :: 0x0200;

SO_REUSESHAREUID :: 0x1025;

SO_SNDBUF :: 0x1001;

SO_SNDLOWAT :: 0x1003;

SO_SNDTIMEO :: 0x1005;

SO_TIMESTAMP :: 0x0400;

SO_TIMESTAMP_MONOTONIC :: 0x0800;

SO_TYPE :: 0x1008;

SO_UPCALLCLOSEWAIT :: 0x1027;

SO_USELOOPBACK :: 0x0040;

SO_WANTMORE :: 0x4000;

SO_WANTOOBFLAG :: 0x8000;

SOCK_MAXADDRLEN :: 255;

socklen_t :: Posix_Api_Types.socklen_t;

SOL_SOCKET :: 0xffff;

SOMAXCONN :: 128;

SONPX_SETOPTSHUT :: 0x000000001;

TCP6_MSS :: 1024;

tcp6_seq :: tcp_seq;

tcp6hdr :: tcphdr;

tcp_cc :: Posix_Api_Sockets.tcp_cc;

TCP_CONNECTION_INFO :: 0x106;

TCP_CONNECTIONTIMEOUT :: 0x20;

TCP_ENABLE_ECN :: 0x104;

TCP_FASTOPEN :: 0x105;

TCP_KEEPALIVE :: 0x10;

TCP_KEEPCNT :: 0x102;

TCP_KEEPINTVL :: 0x101;

TCP_MAX_SACK :: 4;

TCP_MAX_WINSHIFT :: 14;

TCP_MAXHLEN :: 0xf << 2;

TCP_MAXSEG :: 0x02;

TCP_MAXWIN :: 65535;

TCP_MINMSS :: 216;

TCP_MSS :: 512;

TCP_NODELAY :: 0x01;

TCP_NOOPT :: 0x08;

TCP_NOPUSH :: 0x04;

TCP_NOTSENT_LOWAT :: 0x201;

TCP_RXT_CONNDROPTIME :: 0x80;

TCP_RXT_FINDROP :: 0x100;

TCP_SENDMOREACKS :: 0x103;

tcp_seq :: Posix_Api_Sockets.tcp_seq;

TCPCI_FLAG_LOSSRECOVERY :: 0x00000001;

TCPCI_FLAG_REORDERING_DETECTED :: 0x00000002;

TCPCI_OPT_ECN :: 0x00000008;

TCPCI_OPT_SACK :: 0x00000002;

TCPCI_OPT_TIMESTAMPS :: 0x00000001;

TCPCI_OPT_WSCALE :: 0x00000004;

TCPOLEN_CC :: 6;

TCPOLEN_CC_APPA :: TCPOLEN_CC + 2;

TCPOLEN_FASTOPEN_REQ :: 2;

TCPOLEN_MAXSEG :: 4;

TCPOLEN_SACK :: 8;

TCPOLEN_SACK_PERMITTED :: 2;

TCPOLEN_SIGNATURE :: 18;

TCPOLEN_TIMESTAMP :: 10;

TCPOLEN_TSTAMP_APPA :: TCPOLEN_TIMESTAMP + 2;

TCPOLEN_WINDOW :: 3;

TCPOPT_CC :: 11;

TCPOPT_CCECHO :: 13;

TCPOPT_CCNEW :: 12;

TCPOPT_EOL :: 0;

TCPOPT_FASTOPEN :: 34;

TCPOPT_MAXSEG :: 2;

TCPOPT_NOP :: 1;

TCPOPT_SACK :: 5;

TCPOPT_SACK_HDR :: TCPOPT_NOP << 24 | TCPOPT_NOP << 16 | TCPOPT_SACK << 8;

TCPOPT_SACK_PERMITTED :: 4;

TCPOPT_SIGNATURE :: 19;

TCPOPT_TIMESTAMP :: 8;

TCPOPT_TSTAMP_HDR :: TCPOPT_NOP << 24 | TCPOPT_NOP << 16 | TCPOPT_TIMESTAMP << 8 | TCPOLEN_TIMESTAMP;

TCPOPT_WINDOW :: 3;

TH_ACK :: 0x10;

TH_CWR :: 0x80;

TH_ECE :: 0x40;

TH_FIN :: 0x01;

TH_FLAGS :: TH_FIN | TH_SYN | TH_RST | TH_ACK | TH_URG | TH_ECE | TH_CWR;

TH_PUSH :: 0x08;

TH_RST :: 0x04;

TH_SYN :: 0x02;

TH_URG :: 0x20;

TRY_AGAIN :: 2;

TTCP_CLIENT_SND_WND :: 4096;
