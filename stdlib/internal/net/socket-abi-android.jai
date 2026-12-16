// Native socket declarations for android.
#scope_file
#import "internal/bindings/posix/types";
#import "internal/bindings/posix/signals";
#import "internal/bindings/posix/sockets";
Posix_Api_Poll :: #import "internal/bindings/posix/poll";
Posix_Api_Sockets :: #import "internal/bindings/posix/sockets";
Posix_Api_Types :: #import "internal/bindings/posix/types";

libc :: #system_library "libc"; @native(external)
#scope_export

addrinfo :: Posix_Api_Sockets.addrinfo;

AI :: Posix_Api_Sockets.AI;

cmsghdr :: Posix_Api_Sockets.cmsghdr;

fd_set :: Posix_Api_Poll.fd_set;

group_filter :: struct {
    struct {
        using anon_struct: struct {
            gf_interface_aux: u32;
            gf_group_aux: sockaddr_storage;
            gf_fmode_aux: u32;
            gf_numsrc_aux: u32;
            gf_slist: [1] sockaddr_storage;
        };

        #overlay (anon_struct) using anon_struct_1: struct {
            gf_interface: u32;
            gf_group: sockaddr_storage;
            gf_fmode: u32;
            gf_numsrc: u32;

        };
    }
}

group_req :: Posix_Api_Sockets.group_req;

group_source_req :: Posix_Api_Sockets.group_source_req;

hostent :: Posix_Api_Sockets.hostent;

if_nameindex :: Posix_Api_Sockets.if_nameindex;

ifaddrs :: Posix_Api_Sockets.ifaddrs;

in6_addr :: Posix_Api_Sockets.in6_addr;

in6_flowlabel_req :: Posix_Api_Sockets.in6_flowlabel_req;

ip_mreq :: Posix_Api_Sockets.ip_mreq;

IPPROTO :: Posix_Api_Sockets.IPPROTO;

ipv6_mreq :: Posix_Api_Sockets.ipv6_mreq;

mmsghdr :: Posix_Api_Sockets.mmsghdr;

MSG :: Posix_Api_Sockets.MSG;

msghdr :: Posix_Api_Sockets.msghdr;

netent :: Posix_Api_Sockets.netent;

protoent :: Posix_Api_Sockets.protoent;

SCM :: Posix_Api_Sockets.SCM;

servent :: Posix_Api_Sockets.servent;

SOCK :: Posix_Api_Sockets.SOCK;

sockaddr_in :: Posix_Api_Sockets.sockaddr_in;

sockaddr_in6 :: Posix_Api_Sockets.sockaddr_in6;

sockaddr_storage :: struct {
    struct {
        using anon_struct: struct {
            ss_family: sa_family_t;
            __data: [126] u8;
        };

        #overlay (anon_struct) __align: *void;
    }
}

TCP_2 :: Posix_Api_Sockets.TCP_2;

tcphdr :: Posix_Api_Sockets.tcphdr;

ucred :: Posix_Api_Sockets.ucred;

__cmsg_nxthdr :: (__msg: *msghdr, __cmsg: *cmsghdr) -> *cmsghdr #foreign libc;

__FD_CLR_chk :: Posix_Api_Poll.__FD_CLR_chk;

__FD_ISSET_chk :: Posix_Api_Poll.__FD_ISSET_chk;

__FD_SET_chk :: Posix_Api_Poll.__FD_SET_chk;

__get_h_errno :: () -> *s32 #foreign libc;

accept :: (__fd: s32, __addr: *sockaddr, __addr_length: *socklen_t) -> s32 #foreign libc;

accept4 :: (__fd: s32, __addr: *sockaddr, __addr_length: *socklen_t, __flags: SOCK) -> s32 #foreign libc;

bind :: (__fd: s32, __addr: *sockaddr, __addr_length: socklen_t) -> s32 #foreign libc;

bindresvport :: (__fd: s32, __sin: *sockaddr_in) -> s32 #foreign libc;

connect :: (__fd: s32, __addr: *sockaddr, __addr_length: socklen_t) -> s32 #foreign libc;

endhostent :: () -> void #foreign libc;

endnetent :: () -> void #foreign libc;

endprotoent :: () -> void #foreign libc;

endservent :: () -> void #foreign libc;

freeaddrinfo :: (__ptr: *addrinfo) -> void #foreign libc; @FreesArgument

freeifaddrs :: (__ptr: *ifaddrs) -> void #foreign libc;

gai_strerror :: (__error: s32) -> *u8 #foreign libc;

getaddrinfo :: (__node: *u8, __service: *u8, __hints: *addrinfo, __result: **addrinfo) -> s32 #foreign libc;

gethostbyaddr :: (__addr: *void, __length: socklen_t, __type: s32) -> *hostent #foreign libc;

gethostbyaddr_r :: (__addr: *void, __length: socklen_t, __type: s32, __ret: *hostent, __buf: *u8, __buf_size: u64, __result: **hostent, __h_errno_ptr: *s32) -> s32 #foreign libc;

gethostbyname :: (__name: *u8) -> *hostent #foreign libc;

gethostbyname2 :: (__name: *u8, __af: s32) -> *hostent #foreign libc;

gethostbyname2_r :: (__name: *u8, __af: s32, __ret: *hostent, __buf: *u8, __buf_size: u64, __result: **hostent, __h_errno_ptr: *s32) -> s32 #foreign libc;

gethostbyname_r :: (__name: *u8, __ret: *hostent, __buf: *u8, __buf_size: u64, __result: **hostent, __h_errno_ptr: *s32) -> s32 #foreign libc;

gethostent :: () -> *hostent #foreign libc;

getifaddrs :: (__list_ptr: **ifaddrs) -> s32 #foreign libc;

getnameinfo :: (__sa: *sockaddr, __sa_length: socklen_t, __host: *u8, __host_length: u64, __service: *u8, __service_length: u64, __flags: s32) -> s32 #foreign libc;

getnetbyaddr :: (__net: u32, __type: s32) -> *netent #foreign libc;

getnetbyname :: (__name: *u8) -> *netent #foreign libc;

getnetent :: () -> *netent #foreign libc;

getpeername :: (__fd: s32, __addr: *sockaddr, __addr_length: *socklen_t) -> s32 #foreign libc;

getprotobyname :: (__name: *u8) -> *protoent #foreign libc;

getprotobynumber :: (__proto: s32) -> *protoent #foreign libc;

getprotoent :: () -> *protoent #foreign libc;

getservbyname :: (__name: *u8, __proto: *u8) -> *servent #foreign libc;

getservbyport :: (__port_in_network_order: s32, __proto: *u8) -> *servent #foreign libc;

getservent :: () -> *servent #foreign libc;

getsockname :: (__fd: s32, __addr: *sockaddr, __addr_length: *socklen_t) -> s32 #foreign libc;

getsockopt :: (__fd: s32, __level: s32, __option: s32, __value: *void, __value_length: *socklen_t) -> s32 #foreign libc;

herror :: (__s: *u8) -> void #foreign libc;

hstrerror :: (__error: s32) -> *u8 #foreign libc;

htonl :: Posix_Api_Types.htonl;

htons :: Posix_Api_Types.htons;

if_freenameindex :: (__ptr: *if_nameindex) -> void #foreign libc;

if_indextoname :: (__index: u32, __buf: *u8) -> *u8 #foreign libc;

if_nameindex_ :: () -> *if_nameindex #foreign libc "if_nameindex";

if_nametoindex :: (__name: *u8) -> u32 #foreign libc;

in6addr_any: in6_addr #elsewhere libc;

in6addr_loopback: in6_addr #elsewhere libc;

inet_addr :: (__s: *u8) -> in_addr_t #foreign libc;

inet_aton :: (__s: *u8, __addr: *in_addr) -> s32 #foreign libc;

inet_lnaof :: (__addr: in_addr) -> in_addr_t #foreign libc;

inet_makeaddr :: (__net: in_addr_t, __host: in_addr_t) -> in_addr #foreign libc;

inet_netof :: (__addr: in_addr) -> in_addr_t #foreign libc;

inet_network :: (__s: *u8) -> in_addr_t #foreign libc;

inet_nsap_addr :: (__ascii: *u8, __binary: *u8, __n: s32) -> u32 #foreign libc;

inet_nsap_ntoa :: (__binary_length: s32, __binary: *u8, __ascii: *u8) -> *u8 #foreign libc;

inet_ntoa :: (__addr: in_addr) -> *u8 #foreign libc;

inet_ntop :: (__af: s32, __src: *void, __dst: *u8, __size: socklen_t) -> *u8 #foreign libc;

inet_pton :: (__af: s32, __src: *u8, __dst: *void) -> s32 #foreign libc;

listen :: (__fd: s32, __backlog: s32) -> s32 #foreign libc;

ntohl :: Posix_Api_Types.ntohl;

ntohs :: Posix_Api_Types.ntohs;

pselect :: Posix_Api_Poll.pselect;

pselect64 :: (__max_fd_plus_one: s32, __read_fds: *fd_set, __write_fds: *fd_set, __exception_fds: *fd_set, __timeout: *timespec, __mask: *sigset64_t) -> s32 #foreign libc;

recv :: (__fd: s32, __buf: *void, __n: u64, __flags: MSG) -> s64 #foreign libc;

recvfrom :: (__fd: s32, __buf: *void, __n: u64, __flags: MSG, __src_addr: *sockaddr, __src_addr_length: *socklen_t) -> s64 #foreign libc;

recvmmsg :: (__fd: s32, __msgs: *mmsghdr, __msg_count: u32, __flags: MSG, __timeout: *timespec) -> s32 #foreign libc;

recvmsg :: (__fd: s32, __msg: *msghdr, __flags: MSG) -> s64 #foreign libc;

select :: Posix_Api_Poll.select;

send :: (__fd: s32, __buf: *void, __n: u64, __flags: MSG) -> s64 #foreign libc;

sendmmsg :: (__fd: s32, __msgs: *mmsghdr, __msg_count: u32, __flags: MSG) -> s32 #foreign libc;

sendmsg :: (__fd: s32, __msg: *msghdr, __flags: MSG) -> s64 #foreign libc;

sendto :: (__fd: s32, __buf: *void, __n: u64, __flags: MSG, __dst_addr: *sockaddr, __dst_addr_length: socklen_t) -> s64 #foreign libc;

sethostent :: (__stay_open: s32) -> void #foreign libc;

setnetent :: (__stay_open: s32) -> void #foreign libc;

setprotoent :: (__stay_open: s32) -> void #foreign libc;

setservent :: (__stay_open: s32) -> void #foreign libc;

setsockopt :: (__fd: s32, __level: s32, __option: s32, __value: *void, __value_length: socklen_t) -> s32 #foreign libc;

shutdown :: (__fd: s32, __how: SHUT) -> s32 #foreign libc;

socket :: (__af: s32, __type: SOCK, __protocol: IPPROTO) -> s32 #foreign libc;

socketpair :: (__af: s32, __type: SOCK, __protocol: IPPROTO, __fds: *[2] s32) -> s32 #foreign libc;

__kernel_sockaddr_storage :: sockaddr_storage;

__SOCK_SIZE__ :: 16;

_PATH_HEQUIV :: "/system/etc/hosts.equiv";

_PATH_HOSTS :: "/system/etc/hosts";

_PATH_NETWORKS :: "/system/etc/networks";

_PATH_PROTOCOLS :: "/system/etc/protocols";

_PATH_SERVICES :: "/system/etc/services";

AF_ALG :: 38;

AF_APPLETALK :: 5;

AF_ASH :: 18;

AF_ATMPVC :: 8;

AF_ATMSVC :: 20;

AF_AX25 :: 3;

AF_BLUETOOTH :: 31;

AF_BRIDGE :: 7;

AF_CAIF :: 37;

AF_CAN :: 29;

AF_DECnet :: 12;

AF_ECONET :: 19;

AF_IEEE802154 :: 36;

AF_INET :: 2;

AF_INET6 :: 10;

AF_IPX :: 4;

AF_IRDA :: 23;

AF_ISDN :: 34;

AF_IUCV :: 32;

AF_KCM :: 41;

AF_KEY :: 15;

AF_LLC :: 26;

AF_LOCAL :: 1;

AF_MAX :: 43;

AF_NETBEUI :: 13;

AF_NETLINK :: 16;

AF_NETROM :: 6;

AF_NFC :: 39;

AF_PACKET :: 17;

AF_PHONET :: 35;

AF_PPPOX :: 24;

AF_QIPCRTR :: 42;

AF_RDS :: 21;

AF_ROSE :: 11;

AF_ROUTE :: AF_NETLINK;

AF_RXRPC :: 33;

AF_SECURITY :: 14;

AF_SNA :: 22;

AF_TIPC :: 30;

AF_UNIX :: 1;

AF_UNSPEC :: 0;

AF_VSOCK :: 40;

AF_WANPIPE :: 25;

AF_X25 :: 9;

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

fd_mask :: Posix_Api_Poll.fd_mask;

FD_SETSIZE :: Posix_Api_Poll.FD_SETSIZE;

HOST_NOT_FOUND :: 1;

in_addr_t :: Posix_Api_Types.in_addr_t;

in_addr :: Posix_Api_Types.in_addr;

SHUT :: Posix_Api_Sockets.SHUT;

sockaddr :: Posix_Api_Sockets.sockaddr;

linger :: Posix_Api_Sockets.linger;

ip_mreqn :: Posix_Api_Sockets.ip_mreqn;

in_pktinfo :: Posix_Api_Sockets.in_pktinfo;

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

IN_CLASSE_NET :: 0xffffffff;

IN_CLASSE_NSHIFT :: 0;

IN_LOOPBACKNET :: 127;

IN_MULTICAST_NET :: 0xe0000000;

in_port_t :: Posix_Api_Sockets.in_port_t;

INADDR_ALLHOSTS_GROUP :: 0xe0000001;

INADDR_ALLRTRS_GROUP :: 0xe0000002;

INADDR_ALLSNOOPERS_GROUP :: 0xe000006a;

INADDR_LOOPBACK :: 0x7f000001;

INADDR_MAX_LOCAL_GROUP :: 0xe00000ff;

INADDR_UNSPEC_GROUP :: 0xe0000000;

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

IP_LOCAL_PORT_RANGE :: 51;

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

IP_PMTUDISC_DO :: 2;

IP_PMTUDISC_DONT :: 0;

IP_PMTUDISC_INTERFACE :: 4;

IP_PMTUDISC_OMIT :: 5;

IP_PMTUDISC_PROBE :: 3;

IP_PMTUDISC_WANT :: 1;

IP_RECVERR :: 11;

IP_RECVERR_RFC4884 :: 26;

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

IPV6_2292DSTOPTS :: Posix_Api_Sockets.IPV6_2292DSTOPTS;

IPV6_2292HOPLIMIT :: Posix_Api_Sockets.IPV6_2292HOPLIMIT;

IPV6_2292HOPOPTS :: Posix_Api_Sockets.IPV6_2292HOPOPTS;

IPV6_2292PKTINFO :: Posix_Api_Sockets.IPV6_2292PKTINFO;

IPV6_2292PKTOPTIONS :: Posix_Api_Sockets.IPV6_2292PKTOPTIONS;

IPV6_2292RTHDR :: Posix_Api_Sockets.IPV6_2292RTHDR;

IPV6_ADD_MEMBERSHIP :: Posix_Api_Sockets.IPV6_ADD_MEMBERSHIP;

IPV6_ADDR_PREFERENCES :: Posix_Api_Sockets.IPV6_ADDR_PREFERENCES;

IPV6_ADDR_SCOPE_GLOBAL :: 0x0e;

IPV6_ADDR_SCOPE_INTFACELOCAL :: 0x01;

IPV6_ADDR_SCOPE_LINKLOCAL :: 0x02;

IPV6_ADDR_SCOPE_NODELOCAL :: 0x01;

IPV6_ADDR_SCOPE_ORGLOCAL :: 0x08;

IPV6_ADDR_SCOPE_SITELOCAL :: 0x05;

IPV6_ADDRFORM :: Posix_Api_Sockets.IPV6_ADDRFORM;

IPV6_AUTHHDR :: Posix_Api_Sockets.IPV6_AUTHHDR;

IPV6_AUTOFLOWLABEL :: Posix_Api_Sockets.IPV6_AUTOFLOWLABEL;

IPV6_CHECKSUM :: Posix_Api_Sockets.IPV6_CHECKSUM;

IPV6_DONTFRAG :: Posix_Api_Sockets.IPV6_DONTFRAG;

IPV6_DROP_MEMBERSHIP :: Posix_Api_Sockets.IPV6_DROP_MEMBERSHIP;

IPV6_DSTOPTS :: Posix_Api_Sockets.IPV6_DSTOPTS;

IPV6_FL_A_GET :: Posix_Api_Sockets.IPV6_FL_A_GET;

IPV6_FL_A_PUT :: Posix_Api_Sockets.IPV6_FL_A_PUT;

IPV6_FL_A_RENEW :: Posix_Api_Sockets.IPV6_FL_A_RENEW;

IPV6_FL_F_CREATE :: Posix_Api_Sockets.IPV6_FL_F_CREATE;

IPV6_FL_F_EXCL :: Posix_Api_Sockets.IPV6_FL_F_EXCL;

IPV6_FL_F_REFLECT :: Posix_Api_Sockets.IPV6_FL_F_REFLECT;

IPV6_FL_F_REMOTE :: Posix_Api_Sockets.IPV6_FL_F_REMOTE;

IPV6_FL_S_ANY :: Posix_Api_Sockets.IPV6_FL_S_ANY;

IPV6_FL_S_EXCL :: Posix_Api_Sockets.IPV6_FL_S_EXCL;

IPV6_FL_S_NONE :: Posix_Api_Sockets.IPV6_FL_S_NONE;

IPV6_FL_S_PROCESS :: Posix_Api_Sockets.IPV6_FL_S_PROCESS;

IPV6_FL_S_USER :: Posix_Api_Sockets.IPV6_FL_S_USER;

IPV6_FLOWINFO :: Posix_Api_Sockets.IPV6_FLOWINFO;

IPV6_FLOWINFO_FLOWLABEL :: Posix_Api_Sockets.IPV6_FLOWINFO_FLOWLABEL;

IPV6_FLOWINFO_PRIORITY :: Posix_Api_Sockets.IPV6_FLOWINFO_PRIORITY;

IPV6_FLOWINFO_SEND :: Posix_Api_Sockets.IPV6_FLOWINFO_SEND;

IPV6_FLOWLABEL_MGR :: Posix_Api_Sockets.IPV6_FLOWLABEL_MGR;

IPV6_FREEBIND :: Posix_Api_Sockets.IPV6_FREEBIND;

IPV6_HDRINCL :: Posix_Api_Sockets.IPV6_HDRINCL;

IPV6_HOPLIMIT :: Posix_Api_Sockets.IPV6_HOPLIMIT;

IPV6_HOPOPTS :: Posix_Api_Sockets.IPV6_HOPOPTS;

IPV6_IPSEC_POLICY :: Posix_Api_Sockets.IPV6_IPSEC_POLICY;

IPV6_JOIN_ANYCAST :: Posix_Api_Sockets.IPV6_JOIN_ANYCAST;

IPV6_JOIN_GROUP :: IPV6_ADD_MEMBERSHIP;

IPV6_LEAVE_ANYCAST :: Posix_Api_Sockets.IPV6_LEAVE_ANYCAST;

IPV6_LEAVE_GROUP :: IPV6_DROP_MEMBERSHIP;

IPV6_MINHOPCOUNT :: Posix_Api_Sockets.IPV6_MINHOPCOUNT;

IPV6_MTU :: Posix_Api_Sockets.IPV6_MTU;

IPV6_MTU_DISCOVER :: Posix_Api_Sockets.IPV6_MTU_DISCOVER;

IPV6_MULTICAST_ALL :: Posix_Api_Sockets.IPV6_MULTICAST_ALL;

IPV6_MULTICAST_HOPS :: Posix_Api_Sockets.IPV6_MULTICAST_HOPS;

IPV6_MULTICAST_IF :: Posix_Api_Sockets.IPV6_MULTICAST_IF;

IPV6_MULTICAST_LOOP :: Posix_Api_Sockets.IPV6_MULTICAST_LOOP;

IPV6_NEXTHOP :: Posix_Api_Sockets.IPV6_NEXTHOP;

IPV6_ORIGDSTADDR :: Posix_Api_Sockets.IPV6_ORIGDSTADDR;

IPV6_PATHMTU :: Posix_Api_Sockets.IPV6_PATHMTU;

IPV6_PKTINFO :: Posix_Api_Sockets.IPV6_PKTINFO;

IPV6_PMTUDISC_DO :: Posix_Api_Sockets.IPV6_PMTUDISC_DO;

IPV6_PMTUDISC_DONT :: Posix_Api_Sockets.IPV6_PMTUDISC_DONT;

IPV6_PMTUDISC_INTERFACE :: Posix_Api_Sockets.IPV6_PMTUDISC_INTERFACE;

IPV6_PMTUDISC_OMIT :: Posix_Api_Sockets.IPV6_PMTUDISC_OMIT;

IPV6_PMTUDISC_PROBE :: Posix_Api_Sockets.IPV6_PMTUDISC_PROBE;

IPV6_PMTUDISC_WANT :: Posix_Api_Sockets.IPV6_PMTUDISC_WANT;

IPV6_PREFER_SRC_CGA :: Posix_Api_Sockets.IPV6_PREFER_SRC_CGA;

IPV6_PREFER_SRC_COA :: Posix_Api_Sockets.IPV6_PREFER_SRC_COA;

IPV6_PREFER_SRC_HOME :: Posix_Api_Sockets.IPV6_PREFER_SRC_HOME;

IPV6_PREFER_SRC_NONCGA :: Posix_Api_Sockets.IPV6_PREFER_SRC_NONCGA;

IPV6_PREFER_SRC_PUBLIC :: Posix_Api_Sockets.IPV6_PREFER_SRC_PUBLIC;

IPV6_PREFER_SRC_PUBTMP_DEFAULT :: Posix_Api_Sockets.IPV6_PREFER_SRC_PUBTMP_DEFAULT;

IPV6_PREFER_SRC_TMP :: Posix_Api_Sockets.IPV6_PREFER_SRC_TMP;

IPV6_PRIORITY_10 :: Posix_Api_Sockets.IPV6_PRIORITY_10;

IPV6_PRIORITY_11 :: Posix_Api_Sockets.IPV6_PRIORITY_11;

IPV6_PRIORITY_12 :: Posix_Api_Sockets.IPV6_PRIORITY_12;

IPV6_PRIORITY_13 :: Posix_Api_Sockets.IPV6_PRIORITY_13;

IPV6_PRIORITY_14 :: Posix_Api_Sockets.IPV6_PRIORITY_14;

IPV6_PRIORITY_15 :: Posix_Api_Sockets.IPV6_PRIORITY_15;

IPV6_PRIORITY_8 :: Posix_Api_Sockets.IPV6_PRIORITY_8;

IPV6_PRIORITY_9 :: Posix_Api_Sockets.IPV6_PRIORITY_9;

IPV6_PRIORITY_BULK :: Posix_Api_Sockets.IPV6_PRIORITY_BULK;

IPV6_PRIORITY_CONTROL :: Posix_Api_Sockets.IPV6_PRIORITY_CONTROL;

IPV6_PRIORITY_FILLER :: Posix_Api_Sockets.IPV6_PRIORITY_FILLER;

IPV6_PRIORITY_INTERACTIVE :: Posix_Api_Sockets.IPV6_PRIORITY_INTERACTIVE;

IPV6_PRIORITY_RESERVED1 :: Posix_Api_Sockets.IPV6_PRIORITY_RESERVED1;

IPV6_PRIORITY_RESERVED2 :: Posix_Api_Sockets.IPV6_PRIORITY_RESERVED2;

IPV6_PRIORITY_UNATTENDED :: Posix_Api_Sockets.IPV6_PRIORITY_UNATTENDED;

IPV6_PRIORITY_UNCHARACTERIZED :: Posix_Api_Sockets.IPV6_PRIORITY_UNCHARACTERIZED;

IPV6_RECVDSTOPTS :: Posix_Api_Sockets.IPV6_RECVDSTOPTS;

IPV6_RECVERR :: Posix_Api_Sockets.IPV6_RECVERR;

IPV6_RECVERR_RFC4884 :: Posix_Api_Sockets.IPV6_RECVERR_RFC4884;

IPV6_RECVFRAGSIZE :: Posix_Api_Sockets.IPV6_RECVFRAGSIZE;

IPV6_RECVHOPLIMIT :: Posix_Api_Sockets.IPV6_RECVHOPLIMIT;

IPV6_RECVHOPOPTS :: Posix_Api_Sockets.IPV6_RECVHOPOPTS;

IPV6_RECVORIGDSTADDR :: Posix_Api_Sockets.IPV6_RECVORIGDSTADDR;

IPV6_RECVPATHMTU :: Posix_Api_Sockets.IPV6_RECVPATHMTU;

IPV6_RECVPKTINFO :: Posix_Api_Sockets.IPV6_RECVPKTINFO;

IPV6_RECVRTHDR :: Posix_Api_Sockets.IPV6_RECVRTHDR;

IPV6_RECVTCLASS :: Posix_Api_Sockets.IPV6_RECVTCLASS;

IPV6_ROUTER_ALERT :: Posix_Api_Sockets.IPV6_ROUTER_ALERT;

IPV6_ROUTER_ALERT_ISOLATE :: Posix_Api_Sockets.IPV6_ROUTER_ALERT_ISOLATE;

IPV6_RTHDR :: Posix_Api_Sockets.IPV6_RTHDR;

IPV6_RTHDRDSTOPTS :: Posix_Api_Sockets.IPV6_RTHDRDSTOPTS;

IPV6_TCLASS :: Posix_Api_Sockets.IPV6_TCLASS;

IPV6_TLV_CALIPSO :: Posix_Api_Sockets.IPV6_TLV_CALIPSO;

IPV6_TLV_HAO :: Posix_Api_Sockets.IPV6_TLV_HAO;

IPV6_TLV_IOAM :: Posix_Api_Sockets.IPV6_TLV_IOAM;

IPV6_TLV_JUMBO :: Posix_Api_Sockets.IPV6_TLV_JUMBO;

IPV6_TLV_PAD1 :: Posix_Api_Sockets.IPV6_TLV_PAD1;

IPV6_TLV_PADN :: Posix_Api_Sockets.IPV6_TLV_PADN;

IPV6_TLV_ROUTERALERT :: Posix_Api_Sockets.IPV6_TLV_ROUTERALERT;

IPV6_TRANSPARENT :: Posix_Api_Sockets.IPV6_TRANSPARENT;

IPV6_UNICAST_HOPS :: Posix_Api_Sockets.IPV6_UNICAST_HOPS;

IPV6_UNICAST_IF :: Posix_Api_Sockets.IPV6_UNICAST_IF;

IPV6_V6ONLY :: Posix_Api_Sockets.IPV6_V6ONLY;

IPV6_XFRM_POLICY :: Posix_Api_Sockets.IPV6_XFRM_POLICY;

IPX_TYPE :: 1;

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

NI_DGRAM :: 0x00000010;

NI_MAXHOST :: 1025;

NI_MAXSERV :: 32;

NI_NAMEREQD :: 0x00000004;

NI_NOFQDN :: 0x00000001;

NI_NUMERICHOST :: 0x00000002;

NI_NUMERICSERV :: 0x00000008;

NO_ADDRESS :: NO_DATA;

NO_DATA :: 4;

NO_RECOVERY :: 3;

PF_ALG :: AF_ALG;

PF_APPLETALK :: AF_APPLETALK;

PF_ASH :: AF_ASH;

PF_ATMPVC :: AF_ATMPVC;

PF_ATMSVC :: AF_ATMSVC;

PF_AX25 :: AF_AX25;

PF_BLUETOOTH :: AF_BLUETOOTH;

PF_BRIDGE :: AF_BRIDGE;

PF_CAIF :: AF_CAIF;

PF_CAN :: AF_CAN;

PF_DECnet :: AF_DECnet;

PF_ECONET :: AF_ECONET;

PF_IEEE802154 :: AF_IEEE802154;

PF_INET :: AF_INET;

PF_INET6 :: AF_INET6;

PF_IPX :: AF_IPX;

PF_IRDA :: AF_IRDA;

PF_ISDN :: AF_ISDN;

PF_IUCV :: AF_IUCV;

PF_KCM :: AF_KCM;

PF_KEY :: AF_KEY;

PF_LLC :: AF_LLC;

PF_LOCAL :: AF_LOCAL;

PF_MAX :: AF_MAX;

PF_NETBEUI :: AF_NETBEUI;

PF_NETLINK :: AF_NETLINK;

PF_NETROM :: AF_NETROM;

PF_NFC :: AF_NFC;

PF_PACKET :: AF_PACKET;

PF_PHONET :: AF_PHONET;

PF_PPPOX :: AF_PPPOX;

PF_QIPCRTR :: AF_QIPCRTR;

PF_RDS :: AF_RDS;

PF_ROSE :: AF_ROSE;

PF_ROUTE :: AF_ROUTE;

PF_RXRPC :: AF_RXRPC;

PF_SECURITY :: AF_SECURITY;

PF_SNA :: AF_SNA;

PF_TIPC :: AF_TIPC;

PF_UNIX :: AF_UNIX;

PF_UNSPEC :: AF_UNSPEC;

PF_VSOCK :: AF_VSOCK;

PF_WANPIPE :: AF_WANPIPE;

PF_X25 :: AF_X25;

sa_family_t :: Posix_Api_Types.sa_family_t;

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

SO_BUF_LOCK :: 72;

SO_BUSY_POLL :: 46;

SO_BUSY_POLL_BUDGET :: 70;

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

SO_NETNS_COOKIE :: 71;

SO_NO_CHECK :: 11;

SO_NOFCS :: 43;

SO_OOBINLINE :: 10;

SO_PASSCRED :: 16;

SO_PASSSEC :: 34;

SO_PEEK_OFF :: 42;

SO_PEERCRED :: 17;

SO_PEERGROUPS :: 59;

SO_PEERNAME :: 28;

SO_PEERSEC :: 31;

SO_PREFER_BUSY_POLL :: 69;

SO_PRIORITY :: 12;

SO_PROTOCOL :: 38;

SO_RCVBUF :: 8;

SO_RCVBUFFORCE :: 33;

SO_RCVLOWAT :: 18;

SO_RCVMARK :: 75;

SO_RCVTIMEO :: SO_RCVTIMEO_OLD;

SO_RCVTIMEO_NEW :: 66;

SO_RCVTIMEO_OLD :: 20;

SO_RESERVE_MEM :: 73;

SO_REUSEADDR :: 2;

SO_REUSEPORT :: 15;

SO_RXQ_OVFL :: 40;

SO_SECURITY_AUTHENTICATION :: 22;

SO_SECURITY_ENCRYPTION_NETWORK :: 24;

SO_SECURITY_ENCRYPTION_TRANSPORT :: 23;

SO_SELECT_ERR_QUEUE :: 45;

SO_SNDBUF :: 7;

SO_SNDBUFFORCE :: 32;

SO_SNDLOWAT :: 19;

SO_SNDTIMEO :: SO_SNDTIMEO_OLD;

SO_SNDTIMEO_NEW :: 67;

SO_SNDTIMEO_OLD :: 21;

SO_TIMESTAMP :: SO_TIMESTAMP_OLD;

SO_TIMESTAMP_NEW :: 63;

SO_TIMESTAMP_OLD :: 29;

SO_TIMESTAMPING :: SO_TIMESTAMPING_OLD;

SO_TIMESTAMPING_NEW :: 65;

SO_TIMESTAMPING_OLD :: 37;

SO_TIMESTAMPNS :: SO_TIMESTAMPNS_OLD;

SO_TIMESTAMPNS_NEW :: 64;

SO_TIMESTAMPNS_OLD :: 35;

SO_TXREHASH :: 74;

SO_TXTIME :: 61;

SO_TYPE :: 3;

SO_WIFI_STATUS :: 41;

SO_ZEROCOPY :: 60;

socklen_t :: Posix_Api_Types.socklen_t;

SOL_AAL :: 265;

SOL_ALG :: 279;

SOL_ATALK :: 258;

SOL_ATM :: 264;

SOL_AX25 :: 257;

SOL_BLUETOOTH :: 274;

SOL_CAIF :: 278;

SOL_DCCP :: 269;

SOL_DECNET :: 261;

SOL_ICMPV6 :: 58;

SOL_IP :: 0;

SOL_IPV6 :: 41;

SOL_IPX :: 256;

SOL_IRDA :: 266;

SOL_IUCV :: 277;

SOL_KCM :: 281;

SOL_LLC :: 268;

SOL_NETBEUI :: 267;

SOL_NETLINK :: 270;

SOL_NETROM :: 259;

SOL_NFC :: 280;

SOL_PACKET :: 263;

SOL_PNPIPE :: 275;

SOL_PPPOL2TP :: 273;

SOL_RAW :: 255;

SOL_RDS :: 276;

SOL_ROSE :: 260;

SOL_RXRPC :: 272;

SOL_SCTP :: 132;

SOL_SOCKET :: 1;

SOL_TCP :: 6;

SOL_TIPC :: 271;

SOL_TLS :: 282;

SOL_UDP :: 17;

SOL_X25 :: 262;

SOMAXCONN :: 128;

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
