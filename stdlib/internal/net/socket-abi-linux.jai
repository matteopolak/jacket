// Binding names written by hand beside the generated declarations: the socket names of Linux, each the generated
// declaration in internal/bindings/posix.
#scope_file
#import "internal/bindings/posix/types";
Posix_Api_Files :: #import "internal/bindings/posix/files";
Posix_Api_Poll :: #import "internal/bindings/posix/poll";
Close_On_Exec :: #import "internal/net/close-on-exec";
Posix_Api_Sockets :: #import "internal/bindings/posix/sockets";

#scope_export

addrinfo :: Posix_Api_Sockets.addrinfo;

AI :: Posix_Api_Sockets.AI;

cmsghdr :: Posix_Api_Sockets.cmsghdr;

fd_set :: Posix_Api_Poll.fd_set;

gaicb :: Posix_Api_Sockets.gaicb;

group_filter :: Posix_Api_Sockets.group_filter;

group_req :: Posix_Api_Sockets.group_req;

group_source_req :: Posix_Api_Sockets.group_source_req;

hostent :: Posix_Api_Sockets.hostent;

if_nameindex :: Posix_Api_Sockets.if_nameindex;

ifaddr :: Posix_Api_Sockets.ifaddr;

ifaddrs :: Posix_Api_Sockets.ifaddrs;

ifconf :: Posix_Api_Sockets.ifconf;

IFF :: Posix_Api_Sockets.IFF;

ifmap :: Posix_Api_Sockets.ifmap;

ifreq :: Posix_Api_Sockets.ifreq;

in6_addr :: Posix_Api_Sockets.in6_addr;

in6_pktinfo :: Posix_Api_Sockets.in6_pktinfo;

in_addr :: Posix_Api_Sockets.in_addr;

in_pktinfo :: Posix_Api_Sockets.in_pktinfo;

ip6_mtuinfo :: Posix_Api_Sockets.ip6_mtuinfo;

ip_mreq :: Posix_Api_Sockets.ip_mreq;

ip_mreq_source :: Posix_Api_Sockets.ip_mreq_source;

ip_mreqn :: Posix_Api_Sockets.ip_mreqn;

ip_msfilter :: Posix_Api_Sockets.ip_msfilter;

ip_opts :: Posix_Api_Sockets.ip_opts;

IPPORT :: Posix_Api_Sockets.IPPORT;

IPPROTO :: Posix_Api_Sockets.IPPROTO;

IPPROTO_1 :: Posix_Api_Sockets.IPPROTO_1;

ipv6_mreq :: Posix_Api_Sockets.ipv6_mreq;

linger :: Posix_Api_Sockets.linger;

mmsghdr :: Posix_Api_Sockets.mmsghdr;

MSG :: Posix_Api_Sockets.MSG;

msghdr :: Posix_Api_Sockets.msghdr;

netent :: Posix_Api_Sockets.netent;

protoent :: Posix_Api_Sockets.protoent;

SCM :: Posix_Api_Sockets.SCM;

servent :: Posix_Api_Sockets.servent;

SHUT :: Posix_Api_Sockets.SHUT;

SOCK :: Posix_Api_Sockets.__socket_type;

sockaddr :: Posix_Api_Sockets.sockaddr;

sockaddr_in :: Posix_Api_Sockets.sockaddr_in;

sockaddr_in6 :: Posix_Api_Sockets.sockaddr_in6;

sockaddr_storage :: Posix_Api_Sockets.sockaddr_storage;

TCP :: Posix_Api_Sockets.TCP;

TCP_1 :: Posix_Api_Sockets.TCP_1;

tcp_ca_state :: Posix_Api_Sockets.tcp_ca_state;

tcp_cookie_transactions :: Posix_Api_Sockets.tcp_cookie_transactions;

tcp_info :: Posix_Api_Sockets.tcp_info;

tcp_md5sig :: Posix_Api_Sockets.tcp_md5sig;

tcp_repair_opt :: Posix_Api_Sockets.tcp_repair_opt;

tcp_repair_window :: Posix_Api_Sockets.tcp_repair_window;

tcp_zerocopy_receive :: Posix_Api_Sockets.tcp_zerocopy_receive;

tcphdr :: Posix_Api_Sockets.tcphdr;

ucred :: Posix_Api_Sockets.ucred;

__cmsg_nxthdr :: Posix_Api_Sockets.__cmsg_nxthdr;

__h_errno_location :: Posix_Api_Sockets.__h_errno_location;

accept :: Close_On_Exec.accept;

accept4 :: Posix_Api_Sockets.accept4;

bind :: Posix_Api_Sockets.bind;

bindresvport :: Posix_Api_Sockets.bindresvport;

connect :: Posix_Api_Sockets.connect;

endhostent :: Posix_Api_Sockets.endhostent;

endnetent :: Posix_Api_Sockets.endnetent;

endnetgrent :: Posix_Api_Sockets.endnetgrent;

endprotoent :: Posix_Api_Sockets.endprotoent;

endservent :: Posix_Api_Sockets.endservent;

freeaddrinfo :: Posix_Api_Sockets.freeaddrinfo;

freeifaddrs :: Posix_Api_Sockets.freeifaddrs;

gai_strerror :: Posix_Api_Sockets.gai_strerror;

getaddrinfo :: Posix_Api_Sockets.getaddrinfo;

gethostbyaddr :: Posix_Api_Sockets.gethostbyaddr;

gethostbyaddr_r :: Posix_Api_Sockets.gethostbyaddr_r;

gethostbyname :: Posix_Api_Sockets.gethostbyname;

gethostbyname2 :: Posix_Api_Sockets.gethostbyname2;

gethostbyname2_r :: Posix_Api_Sockets.gethostbyname2_r;

gethostbyname_r :: Posix_Api_Sockets.gethostbyname_r;

gethostent :: Posix_Api_Sockets.gethostent;

gethostent_r :: Posix_Api_Sockets.gethostent_r;

getifaddrs :: Posix_Api_Sockets.getifaddrs;

getipv4sourcefilter :: Posix_Api_Sockets.getipv4sourcefilter;

getnameinfo :: Posix_Api_Sockets.getnameinfo;

getnetbyaddr :: Posix_Api_Sockets.getnetbyaddr;

getnetbyaddr_r :: Posix_Api_Sockets.getnetbyaddr_r;

getnetbyname :: Posix_Api_Sockets.getnetbyname;

getnetbyname_r :: Posix_Api_Sockets.getnetbyname_r;

getnetent :: Posix_Api_Sockets.getnetent;

getnetent_r :: Posix_Api_Sockets.getnetent_r;

getnetgrent :: Posix_Api_Sockets.getnetgrent;

getnetgrent_r :: Posix_Api_Sockets.getnetgrent_r;

getpeername :: Posix_Api_Sockets.getpeername;

getprotobyname :: Posix_Api_Sockets.getprotobyname;

getprotobyname_r :: Posix_Api_Sockets.getprotobyname_r;

getprotobynumber :: Posix_Api_Sockets.getprotobynumber;

getprotobynumber_r :: Posix_Api_Sockets.getprotobynumber_r;

getprotoent :: Posix_Api_Sockets.getprotoent;

getprotoent_r :: Posix_Api_Sockets.getprotoent_r;

getservbyname :: Posix_Api_Sockets.getservbyname;

getservbyname_r :: Posix_Api_Sockets.getservbyname_r;

getservbyport :: Posix_Api_Sockets.getservbyport;

getservbyport_r :: Posix_Api_Sockets.getservbyport_r;

getservent :: Posix_Api_Sockets.getservent;

getservent_r :: Posix_Api_Sockets.getservent_r;

getsockname :: Posix_Api_Sockets.getsockname;

getsockopt :: Posix_Api_Sockets.getsockopt;

getsourcefilter :: Posix_Api_Sockets.getsourcefilter;

herror :: Posix_Api_Sockets.herror;

hstrerror :: Posix_Api_Sockets.hstrerror;

htonl :: Posix_Api_Sockets.htonl;

htons :: Posix_Api_Sockets.htons;

if_freenameindex :: Posix_Api_Sockets.if_freenameindex;

if_indextoname :: Posix_Api_Sockets.if_indextoname;

if_nameindex_ :: Posix_Api_Sockets.if_nameindex_;

if_nametoindex :: Posix_Api_Sockets.if_nametoindex;

// The C library's own address variables, as the generated declarations name them.
using,only(in6addr_any, in6addr_loopback) Posix_Api_Sockets;

inet6_opt_append :: Posix_Api_Sockets.inet6_opt_append;

inet6_opt_find :: Posix_Api_Sockets.inet6_opt_find;

inet6_opt_finish :: Posix_Api_Sockets.inet6_opt_finish;

inet6_opt_get_val :: Posix_Api_Sockets.inet6_opt_get_val;

inet6_opt_init :: Posix_Api_Sockets.inet6_opt_init;

inet6_opt_next :: Posix_Api_Sockets.inet6_opt_next;

inet6_opt_set_val :: Posix_Api_Sockets.inet6_opt_set_val;

inet6_option_alloc :: Posix_Api_Sockets.inet6_option_alloc;

inet6_option_append :: Posix_Api_Sockets.inet6_option_append;

inet6_option_find :: Posix_Api_Sockets.inet6_option_find;

inet6_option_init :: Posix_Api_Sockets.inet6_option_init;

inet6_option_next :: Posix_Api_Sockets.inet6_option_next;

inet6_option_space :: Posix_Api_Sockets.inet6_option_space;

inet6_rth_add :: Posix_Api_Sockets.inet6_rth_add;

inet6_rth_getaddr :: Posix_Api_Sockets.inet6_rth_getaddr;

inet6_rth_init :: Posix_Api_Sockets.inet6_rth_init;

inet6_rth_reverse :: Posix_Api_Sockets.inet6_rth_reverse;

inet6_rth_segments :: Posix_Api_Sockets.inet6_rth_segments;

inet6_rth_space :: Posix_Api_Sockets.inet6_rth_space;

inet_addr :: Posix_Api_Sockets.inet_addr;

inet_aton :: Posix_Api_Sockets.inet_aton;

inet_lnaof :: Posix_Api_Sockets.inet_lnaof;

inet_makeaddr :: Posix_Api_Sockets.inet_makeaddr;

inet_netof :: Posix_Api_Sockets.inet_netof;

inet_network :: Posix_Api_Sockets.inet_network;

inet_nsap_addr :: Posix_Api_Sockets.inet_nsap_addr;

inet_nsap_ntoa :: Posix_Api_Sockets.inet_nsap_ntoa;

inet_ntoa :: Posix_Api_Sockets.inet_ntoa;

inet_ntop :: Posix_Api_Sockets.inet_ntop;

inet_pton :: Posix_Api_Sockets.inet_pton;

innetgr :: Posix_Api_Sockets.innetgr;

iruserok :: Posix_Api_Sockets.iruserok;

iruserok_af :: Posix_Api_Sockets.iruserok_af;

isfdtype :: Posix_Api_Sockets.isfdtype;

listen :: Posix_Api_Sockets.listen;

ntohl :: Posix_Api_Sockets.ntohl;

ntohs :: Posix_Api_Sockets.ntohs;

pselect :: Posix_Api_Poll.pselect;

rcmd :: Posix_Api_Sockets.rcmd;

rcmd_af :: Posix_Api_Sockets.rcmd_af;

recv :: Posix_Api_Sockets.recv;

recvfrom :: Posix_Api_Sockets.recvfrom;

recvmmsg :: Posix_Api_Sockets.recvmmsg;

recvmsg :: Posix_Api_Sockets.recvmsg;

rexec :: Posix_Api_Sockets.rexec;

rexec_af :: Posix_Api_Sockets.rexec_af;

rresvport :: Posix_Api_Sockets.rresvport;

rresvport_af :: Posix_Api_Sockets.rresvport_af;

ruserok :: Posix_Api_Sockets.ruserok;

ruserok_af :: Posix_Api_Sockets.ruserok_af;

select :: Posix_Api_Poll.select;

send :: Posix_Api_Sockets.send;

sendmmsg :: Posix_Api_Sockets.sendmmsg;

sendmsg :: Posix_Api_Sockets.sendmsg;

sendto :: Posix_Api_Sockets.sendto;

sethostent :: Posix_Api_Sockets.sethostent;

setipv4sourcefilter :: Posix_Api_Sockets.setipv4sourcefilter;

setnetent :: Posix_Api_Sockets.setnetent;

setnetgrent :: Posix_Api_Sockets.setnetgrent;

setprotoent :: Posix_Api_Sockets.setprotoent;

setservent :: Posix_Api_Sockets.setservent;

setsockopt :: Posix_Api_Sockets.setsockopt;

setsourcefilter :: Posix_Api_Sockets.setsourcefilter;

shutdown :: Posix_Api_Sockets.shutdown;

sockatmark :: Posix_Api_Sockets.sockatmark;

socket :: Close_On_Exec.socket;

socketpair :: Close_On_Exec.socketpair;

__fd_mask :: Posix_Api_Poll.__fd_mask;

__USE_KERNEL_IPV6_DEFS :: Posix_Api_Sockets.__USE_KERNEL_IPV6_DEFS;

_PATH_HEQUIV :: Posix_Api_Sockets._PATH_HEQUIV;

_PATH_HOSTS :: Posix_Api_Sockets._PATH_HOSTS;

_PATH_NETWORKS :: Posix_Api_Sockets._PATH_NETWORKS;

_PATH_NSSWITCH_CONF :: Posix_Api_Sockets._PATH_NSSWITCH_CONF;

_PATH_PROTOCOLS :: Posix_Api_Sockets._PATH_PROTOCOLS;

_PATH_SERVICES :: Posix_Api_Sockets._PATH_SERVICES;

AF_ALG :: Posix_Api_Sockets.AF_ALG;

AF_APPLETALK :: Posix_Api_Sockets.AF_APPLETALK;

AF_ASH :: Posix_Api_Sockets.AF_ASH;

AF_ATMPVC :: Posix_Api_Sockets.AF_ATMPVC;

AF_ATMSVC :: Posix_Api_Sockets.AF_ATMSVC;

AF_AX25 :: Posix_Api_Sockets.AF_AX25;

AF_BLUETOOTH :: Posix_Api_Sockets.AF_BLUETOOTH;

AF_BRIDGE :: Posix_Api_Sockets.AF_BRIDGE;

AF_CAIF :: Posix_Api_Sockets.AF_CAIF;

AF_CAN :: Posix_Api_Sockets.AF_CAN;

AF_DECnet :: Posix_Api_Sockets.AF_DECnet;

AF_ECONET :: Posix_Api_Sockets.AF_ECONET;

AF_FILE :: Posix_Api_Sockets.AF_FILE;

AF_IB :: Posix_Api_Sockets.AF_IB;

AF_IEEE802154 :: Posix_Api_Sockets.AF_IEEE802154;

AF_INET :: Posix_Api_Sockets.AF_INET;

AF_INET6 :: Posix_Api_Sockets.AF_INET6;

AF_IPX :: Posix_Api_Sockets.AF_IPX;

AF_IRDA :: Posix_Api_Sockets.AF_IRDA;

AF_ISDN :: Posix_Api_Sockets.AF_ISDN;

AF_IUCV :: Posix_Api_Sockets.AF_IUCV;

AF_KCM :: Posix_Api_Sockets.AF_KCM;

AF_KEY :: Posix_Api_Sockets.AF_KEY;

AF_LLC :: Posix_Api_Sockets.AF_LLC;

AF_LOCAL :: Posix_Api_Sockets.AF_LOCAL;

AF_MAX :: Posix_Api_Sockets.AF_MAX;

AF_MPLS :: Posix_Api_Sockets.AF_MPLS;

AF_NETBEUI :: Posix_Api_Sockets.AF_NETBEUI;

AF_NETLINK :: Posix_Api_Sockets.AF_NETLINK;

AF_NETROM :: Posix_Api_Sockets.AF_NETROM;

AF_NFC :: Posix_Api_Sockets.AF_NFC;

AF_PACKET :: Posix_Api_Sockets.AF_PACKET;

AF_PHONET :: Posix_Api_Sockets.AF_PHONET;

AF_PPPOX :: Posix_Api_Sockets.AF_PPPOX;

AF_QIPCRTR :: Posix_Api_Sockets.AF_QIPCRTR;

AF_RDS :: Posix_Api_Sockets.AF_RDS;

AF_ROSE :: Posix_Api_Sockets.AF_ROSE;

AF_ROUTE :: Posix_Api_Sockets.AF_ROUTE;

AF_RXRPC :: Posix_Api_Sockets.AF_RXRPC;

AF_SECURITY :: Posix_Api_Sockets.AF_SECURITY;

AF_SMC :: Posix_Api_Sockets.AF_SMC;

AF_SNA :: Posix_Api_Sockets.AF_SNA;

AF_TIPC :: Posix_Api_Sockets.AF_TIPC;

AF_UNIX :: Posix_Api_Sockets.AF_UNIX;

AF_UNSPEC :: Posix_Api_Sockets.AF_UNSPEC;

AF_VSOCK :: Posix_Api_Sockets.AF_VSOCK;

AF_WANPIPE :: Posix_Api_Sockets.AF_WANPIPE;

AF_X25 :: Posix_Api_Sockets.AF_X25;

AF_XDP :: Posix_Api_Sockets.AF_XDP;

EAI_ADDRFAMILY :: Posix_Api_Sockets.EAI_ADDRFAMILY;

EAI_AGAIN :: Posix_Api_Sockets.EAI_AGAIN;

EAI_ALLDONE :: Posix_Api_Sockets.EAI_ALLDONE;

EAI_BADFLAGS :: Posix_Api_Sockets.EAI_BADFLAGS;

EAI_CANCELED :: Posix_Api_Sockets.EAI_CANCELED;

EAI_FAIL :: Posix_Api_Sockets.EAI_FAIL;

EAI_FAMILY :: Posix_Api_Sockets.EAI_FAMILY;

EAI_IDN_ENCODE :: Posix_Api_Sockets.EAI_IDN_ENCODE;

EAI_INPROGRESS :: Posix_Api_Sockets.EAI_INPROGRESS;

EAI_INTR :: Posix_Api_Sockets.EAI_INTR;

EAI_MEMORY :: Posix_Api_Sockets.EAI_MEMORY;

EAI_NODATA :: Posix_Api_Sockets.EAI_NODATA;

EAI_NONAME :: Posix_Api_Sockets.EAI_NONAME;

EAI_NOTCANCELED :: Posix_Api_Sockets.EAI_NOTCANCELED;

EAI_OVERFLOW :: Posix_Api_Sockets.EAI_OVERFLOW;

EAI_SERVICE :: Posix_Api_Sockets.EAI_SERVICE;

EAI_SOCKTYPE :: Posix_Api_Sockets.EAI_SOCKTYPE;

EAI_SYSTEM :: Posix_Api_Sockets.EAI_SYSTEM;

fd_mask :: Posix_Api_Poll.fd_mask;

GAI_NOWAIT :: Posix_Api_Sockets.GAI_NOWAIT;

GAI_WAIT :: Posix_Api_Sockets.GAI_WAIT;

HOST_NOT_FOUND :: Posix_Api_Sockets.HOST_NOT_FOUND;

IF_NAMESIZE :: Posix_Api_Sockets.IF_NAMESIZE;

IFHWADDRLEN :: Posix_Api_Sockets.IFHWADDRLEN;

IFNAMSIZ :: Posix_Api_Sockets.IFNAMSIZ;

in_addr_t :: Posix_Api_Sockets.in_addr_t;

IN_CLASSA_HOST :: Posix_Api_Sockets.IN_CLASSA_HOST;

IN_CLASSA_MAX :: Posix_Api_Sockets.IN_CLASSA_MAX;

IN_CLASSA_NET :: Posix_Api_Sockets.IN_CLASSA_NET;

IN_CLASSA_NSHIFT :: Posix_Api_Sockets.IN_CLASSA_NSHIFT;

IN_CLASSB_HOST :: Posix_Api_Sockets.IN_CLASSB_HOST;

IN_CLASSB_MAX :: Posix_Api_Sockets.IN_CLASSB_MAX;

IN_CLASSB_NET :: Posix_Api_Sockets.IN_CLASSB_NET;

IN_CLASSB_NSHIFT :: Posix_Api_Sockets.IN_CLASSB_NSHIFT;

IN_CLASSC_HOST :: Posix_Api_Sockets.IN_CLASSC_HOST;

IN_CLASSC_NET :: Posix_Api_Sockets.IN_CLASSC_NET;

IN_CLASSC_NSHIFT :: Posix_Api_Sockets.IN_CLASSC_NSHIFT;

IN_LOOPBACKNET :: Posix_Api_Sockets.IN_LOOPBACKNET;

in_port_t :: Posix_Api_Sockets.in_port_t;

INADDR_ALLHOSTS_GROUP :: Posix_Api_Sockets.INADDR_ALLHOSTS_GROUP;

INADDR_ALLRTRS_GROUP :: Posix_Api_Sockets.INADDR_ALLRTRS_GROUP;

INADDR_ALLSNOOPERS_GROUP :: Posix_Api_Sockets.INADDR_ALLSNOOPERS_GROUP;

INADDR_ANY :: Posix_Api_Sockets.INADDR_ANY;

INADDR_BROADCAST :: Posix_Api_Sockets.INADDR_BROADCAST;

INADDR_LOOPBACK :: Posix_Api_Sockets.INADDR_LOOPBACK;

INADDR_MAX_LOCAL_GROUP :: Posix_Api_Sockets.INADDR_MAX_LOCAL_GROUP;

INADDR_NONE :: Posix_Api_Sockets.INADDR_NONE;

INADDR_UNSPEC_GROUP :: Posix_Api_Sockets.INADDR_UNSPEC_GROUP;

INET6_ADDRSTRLEN :: Posix_Api_Sockets.INET6_ADDRSTRLEN;

INET_ADDRSTRLEN :: Posix_Api_Sockets.INET_ADDRSTRLEN;

IP_ADD_MEMBERSHIP :: Posix_Api_Sockets.IP_ADD_MEMBERSHIP;

IP_ADD_SOURCE_MEMBERSHIP :: Posix_Api_Sockets.IP_ADD_SOURCE_MEMBERSHIP;

IP_BIND_ADDRESS_NO_PORT :: Posix_Api_Sockets.IP_BIND_ADDRESS_NO_PORT;

IP_BLOCK_SOURCE :: Posix_Api_Sockets.IP_BLOCK_SOURCE;

IP_CHECKSUM :: Posix_Api_Sockets.IP_CHECKSUM;

IP_DEFAULT_MULTICAST_LOOP :: Posix_Api_Sockets.IP_DEFAULT_MULTICAST_LOOP;

IP_DEFAULT_MULTICAST_TTL :: Posix_Api_Sockets.IP_DEFAULT_MULTICAST_TTL;

IP_DROP_MEMBERSHIP :: Posix_Api_Sockets.IP_DROP_MEMBERSHIP;

IP_DROP_SOURCE_MEMBERSHIP :: Posix_Api_Sockets.IP_DROP_SOURCE_MEMBERSHIP;

IP_FREEBIND :: Posix_Api_Sockets.IP_FREEBIND;

IP_HDRINCL :: Posix_Api_Sockets.IP_HDRINCL;

IP_IPSEC_POLICY :: Posix_Api_Sockets.IP_IPSEC_POLICY;

IP_MAX_MEMBERSHIPS :: Posix_Api_Sockets.IP_MAX_MEMBERSHIPS;

IP_MINTTL :: Posix_Api_Sockets.IP_MINTTL;

IP_MSFILTER :: Posix_Api_Sockets.IP_MSFILTER;

IP_MTU :: Posix_Api_Sockets.IP_MTU;

IP_MTU_DISCOVER :: Posix_Api_Sockets.IP_MTU_DISCOVER;

IP_MULTICAST_ALL :: Posix_Api_Sockets.IP_MULTICAST_ALL;

IP_MULTICAST_IF :: Posix_Api_Sockets.IP_MULTICAST_IF;

IP_MULTICAST_LOOP :: Posix_Api_Sockets.IP_MULTICAST_LOOP;

IP_MULTICAST_TTL :: Posix_Api_Sockets.IP_MULTICAST_TTL;

IP_NODEFRAG :: Posix_Api_Sockets.IP_NODEFRAG;

IP_OPTIONS :: Posix_Api_Sockets.IP_OPTIONS;

IP_ORIGDSTADDR :: Posix_Api_Sockets.IP_ORIGDSTADDR;

IP_PASSSEC :: Posix_Api_Sockets.IP_PASSSEC;

IP_PKTINFO :: Posix_Api_Sockets.IP_PKTINFO;

IP_PKTOPTIONS :: Posix_Api_Sockets.IP_PKTOPTIONS;

IP_PMTUDISC :: Posix_Api_Sockets.IP_PMTUDISC;

IP_PMTUDISC_DO :: Posix_Api_Sockets.IP_PMTUDISC_DO;

IP_PMTUDISC_DONT :: Posix_Api_Sockets.IP_PMTUDISC_DONT;

IP_PMTUDISC_INTERFACE :: Posix_Api_Sockets.IP_PMTUDISC_INTERFACE;

IP_PMTUDISC_OMIT :: Posix_Api_Sockets.IP_PMTUDISC_OMIT;

IP_PMTUDISC_PROBE :: Posix_Api_Sockets.IP_PMTUDISC_PROBE;

IP_PMTUDISC_WANT :: Posix_Api_Sockets.IP_PMTUDISC_WANT;

IP_RECVERR :: Posix_Api_Sockets.IP_RECVERR;

IP_RECVFRAGSIZE :: Posix_Api_Sockets.IP_RECVFRAGSIZE;

IP_RECVOPTS :: Posix_Api_Sockets.IP_RECVOPTS;

IP_RECVORIGDSTADDR :: Posix_Api_Sockets.IP_RECVORIGDSTADDR;

IP_RECVRETOPTS :: Posix_Api_Sockets.IP_RECVRETOPTS;

IP_RECVTOS :: Posix_Api_Sockets.IP_RECVTOS;

IP_RECVTTL :: Posix_Api_Sockets.IP_RECVTTL;

IP_RETOPTS :: Posix_Api_Sockets.IP_RETOPTS;

IP_ROUTER_ALERT :: Posix_Api_Sockets.IP_ROUTER_ALERT;

IP_TOS :: Posix_Api_Sockets.IP_TOS;

IP_TRANSPARENT :: Posix_Api_Sockets.IP_TRANSPARENT;

IP_TTL :: Posix_Api_Sockets.IP_TTL;

IP_UNBLOCK_SOURCE :: Posix_Api_Sockets.IP_UNBLOCK_SOURCE;

IP_UNICAST_IF :: Posix_Api_Sockets.IP_UNICAST_IF;

IP_XFRM_POLICY :: Posix_Api_Sockets.IP_XFRM_POLICY;

IPPORT_RESERVED :: Posix_Api_Sockets.IPPORT_RESERVED;

IPV6_2292DSTOPTS :: Posix_Api_Sockets.IPV6_2292DSTOPTS;

IPV6_2292HOPLIMIT :: Posix_Api_Sockets.IPV6_2292HOPLIMIT;

IPV6_2292HOPOPTS :: Posix_Api_Sockets.IPV6_2292HOPOPTS;

IPV6_2292PKTINFO :: Posix_Api_Sockets.IPV6_2292PKTINFO;

IPV6_2292PKTOPTIONS :: Posix_Api_Sockets.IPV6_2292PKTOPTIONS;

IPV6_2292RTHDR :: Posix_Api_Sockets.IPV6_2292RTHDR;

IPV6_ADD_MEMBERSHIP :: Posix_Api_Sockets.IPV6_ADD_MEMBERSHIP;

IPV6_ADDR_PREFERENCES :: Posix_Api_Sockets.IPV6_ADDR_PREFERENCES;

IPV6_ADDRFORM :: Posix_Api_Sockets.IPV6_ADDRFORM;

IPV6_AUTHHDR :: Posix_Api_Sockets.IPV6_AUTHHDR;

IPV6_AUTOFLOWLABEL :: Posix_Api_Sockets.IPV6_AUTOFLOWLABEL;

IPV6_CHECKSUM :: Posix_Api_Sockets.IPV6_CHECKSUM;

IPV6_DONTFRAG :: Posix_Api_Sockets.IPV6_DONTFRAG;

IPV6_DROP_MEMBERSHIP :: Posix_Api_Sockets.IPV6_DROP_MEMBERSHIP;

IPV6_DSTOPTS :: Posix_Api_Sockets.IPV6_DSTOPTS;

IPV6_FREEBIND :: Posix_Api_Sockets.IPV6_FREEBIND;

IPV6_HDRINCL :: Posix_Api_Sockets.IPV6_HDRINCL;

IPV6_HOPLIMIT :: Posix_Api_Sockets.IPV6_HOPLIMIT;

IPV6_HOPOPTS :: Posix_Api_Sockets.IPV6_HOPOPTS;

IPV6_IPSEC_POLICY :: Posix_Api_Sockets.IPV6_IPSEC_POLICY;

IPV6_JOIN_ANYCAST :: Posix_Api_Sockets.IPV6_JOIN_ANYCAST;

IPV6_JOIN_GROUP :: Posix_Api_Sockets.IPV6_JOIN_GROUP;

IPV6_LEAVE_ANYCAST :: Posix_Api_Sockets.IPV6_LEAVE_ANYCAST;

IPV6_LEAVE_GROUP :: Posix_Api_Sockets.IPV6_LEAVE_GROUP;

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

IPV6_RECVDSTOPTS :: Posix_Api_Sockets.IPV6_RECVDSTOPTS;

IPV6_RECVERR :: Posix_Api_Sockets.IPV6_RECVERR;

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

IPV6_RTHDR_LOOSE :: Posix_Api_Sockets.IPV6_RTHDR_LOOSE;

IPV6_RTHDR_STRICT :: Posix_Api_Sockets.IPV6_RTHDR_STRICT;

IPV6_RTHDR_TYPE_0 :: Posix_Api_Sockets.IPV6_RTHDR_TYPE_0;

IPV6_RTHDRDSTOPTS :: Posix_Api_Sockets.IPV6_RTHDRDSTOPTS;

IPV6_RXDSTOPTS :: Posix_Api_Sockets.IPV6_RXDSTOPTS;

IPV6_RXHOPOPTS :: Posix_Api_Sockets.IPV6_RXHOPOPTS;

IPV6_TCLASS :: Posix_Api_Sockets.IPV6_TCLASS;

IPV6_TRANSPARENT :: Posix_Api_Sockets.IPV6_TRANSPARENT;

IPV6_UNICAST_HOPS :: Posix_Api_Sockets.IPV6_UNICAST_HOPS;

IPV6_UNICAST_IF :: Posix_Api_Sockets.IPV6_UNICAST_IF;

IPV6_V6ONLY :: Posix_Api_Sockets.IPV6_V6ONLY;

IPV6_XFRM_POLICY :: Posix_Api_Sockets.IPV6_XFRM_POLICY;

MCAST_BLOCK_SOURCE :: Posix_Api_Sockets.MCAST_BLOCK_SOURCE;

MCAST_EXCLUDE :: Posix_Api_Sockets.MCAST_EXCLUDE;

MCAST_INCLUDE :: Posix_Api_Sockets.MCAST_INCLUDE;

MCAST_JOIN_GROUP :: Posix_Api_Sockets.MCAST_JOIN_GROUP;

MCAST_JOIN_SOURCE_GROUP :: Posix_Api_Sockets.MCAST_JOIN_SOURCE_GROUP;

MCAST_LEAVE_GROUP :: Posix_Api_Sockets.MCAST_LEAVE_GROUP;

MCAST_LEAVE_SOURCE_GROUP :: Posix_Api_Sockets.MCAST_LEAVE_SOURCE_GROUP;

MCAST_MSFILTER :: Posix_Api_Sockets.MCAST_MSFILTER;

MCAST_UNBLOCK_SOURCE :: Posix_Api_Sockets.MCAST_UNBLOCK_SOURCE;

NETDB_INTERNAL :: Posix_Api_Sockets.NETDB_INTERNAL;

NETDB_SUCCESS :: Posix_Api_Sockets.NETDB_SUCCESS;

NI_DGRAM :: Posix_Api_Sockets.NI_DGRAM;

NI_IDN :: Posix_Api_Sockets.NI_IDN;

NI_MAXHOST :: Posix_Api_Sockets.NI_MAXHOST;

NI_MAXSERV :: Posix_Api_Sockets.NI_MAXSERV;

NI_NAMEREQD :: Posix_Api_Sockets.NI_NAMEREQD;

NI_NOFQDN :: Posix_Api_Sockets.NI_NOFQDN;

NI_NUMERICHOST :: Posix_Api_Sockets.NI_NUMERICHOST;

NI_NUMERICSERV :: Posix_Api_Sockets.NI_NUMERICSERV;

NO_ADDRESS :: Posix_Api_Sockets.NO_ADDRESS;

NO_DATA :: Posix_Api_Sockets.NO_DATA;

NO_RECOVERY :: Posix_Api_Sockets.NO_RECOVERY;

PF_ALG :: Posix_Api_Sockets.PF_ALG;

PF_APPLETALK :: Posix_Api_Sockets.PF_APPLETALK;

PF_ASH :: Posix_Api_Sockets.PF_ASH;

PF_ATMPVC :: Posix_Api_Sockets.PF_ATMPVC;

PF_ATMSVC :: Posix_Api_Sockets.PF_ATMSVC;

PF_AX25 :: Posix_Api_Sockets.PF_AX25;

PF_BLUETOOTH :: Posix_Api_Sockets.PF_BLUETOOTH;

PF_BRIDGE :: Posix_Api_Sockets.PF_BRIDGE;

PF_CAIF :: Posix_Api_Sockets.PF_CAIF;

PF_CAN :: Posix_Api_Sockets.PF_CAN;

PF_DECnet :: Posix_Api_Sockets.PF_DECnet;

PF_ECONET :: Posix_Api_Sockets.PF_ECONET;

PF_FILE :: Posix_Api_Sockets.PF_FILE;

PF_IB :: Posix_Api_Sockets.PF_IB;

PF_IEEE802154 :: Posix_Api_Sockets.PF_IEEE802154;

PF_INET :: Posix_Api_Sockets.PF_INET;

PF_INET6 :: Posix_Api_Sockets.PF_INET6;

PF_IPX :: Posix_Api_Sockets.PF_IPX;

PF_IRDA :: Posix_Api_Sockets.PF_IRDA;

PF_ISDN :: Posix_Api_Sockets.PF_ISDN;

PF_IUCV :: Posix_Api_Sockets.PF_IUCV;

PF_KCM :: Posix_Api_Sockets.PF_KCM;

PF_KEY :: Posix_Api_Sockets.PF_KEY;

PF_LLC :: Posix_Api_Sockets.PF_LLC;

PF_LOCAL :: Posix_Api_Sockets.PF_LOCAL;

PF_MAX :: Posix_Api_Sockets.PF_MAX;

PF_MPLS :: Posix_Api_Sockets.PF_MPLS;

PF_NETBEUI :: Posix_Api_Sockets.PF_NETBEUI;

PF_NETLINK :: Posix_Api_Sockets.PF_NETLINK;

PF_NETROM :: Posix_Api_Sockets.PF_NETROM;

PF_NFC :: Posix_Api_Sockets.PF_NFC;

PF_PACKET :: Posix_Api_Sockets.PF_PACKET;

PF_PHONET :: Posix_Api_Sockets.PF_PHONET;

PF_PPPOX :: Posix_Api_Sockets.PF_PPPOX;

PF_QIPCRTR :: Posix_Api_Sockets.PF_QIPCRTR;

PF_RDS :: Posix_Api_Sockets.PF_RDS;

PF_ROSE :: Posix_Api_Sockets.PF_ROSE;

PF_ROUTE :: Posix_Api_Sockets.PF_ROUTE;

PF_RXRPC :: Posix_Api_Sockets.PF_RXRPC;

PF_SECURITY :: Posix_Api_Sockets.PF_SECURITY;

PF_SMC :: Posix_Api_Sockets.PF_SMC;

PF_SNA :: Posix_Api_Sockets.PF_SNA;

PF_TIPC :: Posix_Api_Sockets.PF_TIPC;

PF_UNIX :: Posix_Api_Sockets.PF_UNIX;

PF_UNSPEC :: Posix_Api_Sockets.PF_UNSPEC;

PF_VSOCK :: Posix_Api_Sockets.PF_VSOCK;

PF_WANPIPE :: Posix_Api_Sockets.PF_WANPIPE;

PF_X25 :: Posix_Api_Sockets.PF_X25;

PF_XDP :: Posix_Api_Sockets.PF_XDP;

sa_family_t :: Posix_Api_Sockets.sa_family_t;

SO_ACCEPTCONN :: Posix_Api_Sockets.SO_ACCEPTCONN;

SO_ATTACH_BPF :: Posix_Api_Sockets.SO_ATTACH_BPF;

SO_ATTACH_FILTER :: Posix_Api_Sockets.SO_ATTACH_FILTER;

SO_ATTACH_REUSEPORT_CBPF :: Posix_Api_Sockets.SO_ATTACH_REUSEPORT_CBPF;

SO_ATTACH_REUSEPORT_EBPF :: Posix_Api_Sockets.SO_ATTACH_REUSEPORT_EBPF;

SO_BINDTODEVICE :: Posix_Api_Sockets.SO_BINDTODEVICE;

SO_BINDTOIFINDEX :: Posix_Api_Sockets.SO_BINDTOIFINDEX;

SO_BPF_EXTENSIONS :: Posix_Api_Sockets.SO_BPF_EXTENSIONS;

SO_BROADCAST :: Posix_Api_Sockets.SO_BROADCAST;

SO_BSDCOMPAT :: Posix_Api_Sockets.SO_BSDCOMPAT;

SO_BUSY_POLL :: Posix_Api_Sockets.SO_BUSY_POLL;

SO_CNX_ADVICE :: Posix_Api_Sockets.SO_CNX_ADVICE;

SO_COOKIE :: Posix_Api_Sockets.SO_COOKIE;

SO_DEBUG :: Posix_Api_Sockets.SO_DEBUG;

SO_DETACH_BPF :: Posix_Api_Sockets.SO_DETACH_BPF;

SO_DETACH_FILTER :: Posix_Api_Sockets.SO_DETACH_FILTER;

SO_DETACH_REUSEPORT_BPF :: Posix_Api_Sockets.SO_DETACH_REUSEPORT_BPF;

SO_DOMAIN :: Posix_Api_Sockets.SO_DOMAIN;

SO_DONTROUTE :: Posix_Api_Sockets.SO_DONTROUTE;

SO_ERROR :: Posix_Api_Sockets.SO_ERROR;

SO_GET_FILTER :: Posix_Api_Sockets.SO_GET_FILTER;

SO_INCOMING_CPU :: Posix_Api_Sockets.SO_INCOMING_CPU;

SO_INCOMING_NAPI_ID :: Posix_Api_Sockets.SO_INCOMING_NAPI_ID;

SO_KEEPALIVE :: Posix_Api_Sockets.SO_KEEPALIVE;

SO_LINGER :: Posix_Api_Sockets.SO_LINGER;

SO_LOCK_FILTER :: Posix_Api_Sockets.SO_LOCK_FILTER;

SO_MARK :: Posix_Api_Sockets.SO_MARK;

SO_MAX_PACING_RATE :: Posix_Api_Sockets.SO_MAX_PACING_RATE;

SO_MEMINFO :: Posix_Api_Sockets.SO_MEMINFO;

SO_NO_CHECK :: Posix_Api_Sockets.SO_NO_CHECK;

SO_NOFCS :: Posix_Api_Sockets.SO_NOFCS;

SO_OOBINLINE :: Posix_Api_Sockets.SO_OOBINLINE;

#if ARCHITECTURE == .POWERPC64 {
    SO_PASSCRED :: 20;
} else {
    SO_PASSCRED :: 16;
}

SO_PASSSEC :: Posix_Api_Sockets.SO_PASSSEC;

SO_PEEK_OFF :: Posix_Api_Sockets.SO_PEEK_OFF;

#if ARCHITECTURE == .POWERPC64 {
    SO_PEERCRED :: 21;
} else {
    SO_PEERCRED :: 17;
}

SO_PEERGROUPS :: Posix_Api_Sockets.SO_PEERGROUPS;

SO_PEERNAME :: Posix_Api_Sockets.SO_PEERNAME;

SO_PEERSEC :: Posix_Api_Sockets.SO_PEERSEC;

SO_PRIORITY :: Posix_Api_Sockets.SO_PRIORITY;

SO_PROTOCOL :: Posix_Api_Sockets.SO_PROTOCOL;

SO_RCVBUF :: Posix_Api_Sockets.SO_RCVBUF;

SO_RCVBUFFORCE :: Posix_Api_Sockets.SO_RCVBUFFORCE;

#if ARCHITECTURE == .POWERPC64 {
    SO_RCVLOWAT :: 16;
} else {
    SO_RCVLOWAT :: 18;
}

SO_RCVTIMEO :: Posix_Api_Sockets.SO_RCVTIMEO;

SO_RCVTIMEO_NEW :: Posix_Api_Sockets.SO_RCVTIMEO_NEW;

#if ARCHITECTURE == .POWERPC64 {
    SO_RCVTIMEO_OLD :: 18;
} else {
    SO_RCVTIMEO_OLD :: 20;
}

SO_REUSEADDR :: Posix_Api_Sockets.SO_REUSEADDR;

SO_REUSEPORT :: Posix_Api_Sockets.SO_REUSEPORT;

SO_RXQ_OVFL :: Posix_Api_Sockets.SO_RXQ_OVFL;

SO_SECURITY_AUTHENTICATION :: Posix_Api_Sockets.SO_SECURITY_AUTHENTICATION;

SO_SECURITY_ENCRYPTION_NETWORK :: Posix_Api_Sockets.SO_SECURITY_ENCRYPTION_NETWORK;

SO_SECURITY_ENCRYPTION_TRANSPORT :: Posix_Api_Sockets.SO_SECURITY_ENCRYPTION_TRANSPORT;

SO_SELECT_ERR_QUEUE :: Posix_Api_Sockets.SO_SELECT_ERR_QUEUE;

SO_SNDBUF :: Posix_Api_Sockets.SO_SNDBUF;

SO_SNDBUFFORCE :: Posix_Api_Sockets.SO_SNDBUFFORCE;

#if ARCHITECTURE == .POWERPC64 {
    SO_SNDLOWAT :: 17;
} else {
    SO_SNDLOWAT :: 19;
}

SO_SNDTIMEO :: Posix_Api_Sockets.SO_SNDTIMEO;

SO_SNDTIMEO_NEW :: Posix_Api_Sockets.SO_SNDTIMEO_NEW;

#if ARCHITECTURE == .POWERPC64 {
    SO_SNDTIMEO_OLD :: 19;
} else {
    SO_SNDTIMEO_OLD :: 21;
}

SO_TIMESTAMP :: Posix_Api_Sockets.SO_TIMESTAMP;

SO_TIMESTAMP_NEW :: Posix_Api_Sockets.SO_TIMESTAMP_NEW;

SO_TIMESTAMP_OLD :: Posix_Api_Sockets.SO_TIMESTAMP_OLD;

SO_TIMESTAMPING :: Posix_Api_Sockets.SO_TIMESTAMPING;

SO_TIMESTAMPING_NEW :: Posix_Api_Sockets.SO_TIMESTAMPING_NEW;

SO_TIMESTAMPING_OLD :: Posix_Api_Sockets.SO_TIMESTAMPING_OLD;

SO_TIMESTAMPNS :: Posix_Api_Sockets.SO_TIMESTAMPNS;

SO_TIMESTAMPNS_NEW :: Posix_Api_Sockets.SO_TIMESTAMPNS_NEW;

SO_TIMESTAMPNS_OLD :: Posix_Api_Sockets.SO_TIMESTAMPNS_OLD;

SO_TXTIME :: Posix_Api_Sockets.SO_TXTIME;

SO_TYPE :: Posix_Api_Sockets.SO_TYPE;

SO_WIFI_STATUS :: Posix_Api_Sockets.SO_WIFI_STATUS;

SO_ZEROCOPY :: Posix_Api_Sockets.SO_ZEROCOPY;

socklen_t :: Posix_Api_Files.socklen_t;

SOL_AAL :: Posix_Api_Sockets.SOL_AAL;

SOL_ALG :: Posix_Api_Sockets.SOL_ALG;

SOL_ATM :: Posix_Api_Sockets.SOL_ATM;

SOL_BLUETOOTH :: Posix_Api_Sockets.SOL_BLUETOOTH;

SOL_CAIF :: Posix_Api_Sockets.SOL_CAIF;

SOL_DCCP :: Posix_Api_Sockets.SOL_DCCP;

SOL_DECNET :: Posix_Api_Sockets.SOL_DECNET;

SOL_ICMPV6 :: Posix_Api_Sockets.SOL_ICMPV6;

SOL_IP :: Posix_Api_Sockets.SOL_IP;

SOL_IPV6 :: Posix_Api_Sockets.SOL_IPV6;

SOL_IRDA :: Posix_Api_Sockets.SOL_IRDA;

SOL_IUCV :: Posix_Api_Sockets.SOL_IUCV;

SOL_KCM :: Posix_Api_Sockets.SOL_KCM;

SOL_LLC :: Posix_Api_Sockets.SOL_LLC;

SOL_NETBEUI :: Posix_Api_Sockets.SOL_NETBEUI;

SOL_NETLINK :: Posix_Api_Sockets.SOL_NETLINK;

SOL_NFC :: Posix_Api_Sockets.SOL_NFC;

SOL_PACKET :: Posix_Api_Sockets.SOL_PACKET;

SOL_PNPIPE :: Posix_Api_Sockets.SOL_PNPIPE;

SOL_PPPOL2TP :: Posix_Api_Sockets.SOL_PPPOL2TP;

SOL_RAW :: Posix_Api_Sockets.SOL_RAW;

SOL_RDS :: Posix_Api_Sockets.SOL_RDS;

SOL_RXRPC :: Posix_Api_Sockets.SOL_RXRPC;

SOL_SOCKET :: Posix_Api_Sockets.SOL_SOCKET;

SOL_TCP :: Posix_Api_Sockets.SOL_TCP;

SOL_TIPC :: Posix_Api_Sockets.SOL_TIPC;

SOL_TLS :: Posix_Api_Sockets.SOL_TLS;

SOL_X25 :: Posix_Api_Sockets.SOL_X25;

SOL_XDP :: Posix_Api_Sockets.SOL_XDP;

SOMAXCONN :: Posix_Api_Sockets.SOMAXCONN;

TCP_CC_INFO :: Posix_Api_Sockets.TCP_CC_INFO;

TCP_CM_INQ :: Posix_Api_Sockets.TCP_CM_INQ;

TCP_CONGESTION :: Posix_Api_Sockets.TCP_CONGESTION;

TCP_COOKIE_IN_ALWAYS :: Posix_Api_Sockets.TCP_COOKIE_IN_ALWAYS;

TCP_COOKIE_MAX :: Posix_Api_Sockets.TCP_COOKIE_MAX;

TCP_COOKIE_MIN :: Posix_Api_Sockets.TCP_COOKIE_MIN;

TCP_COOKIE_OUT_NEVER :: Posix_Api_Sockets.TCP_COOKIE_OUT_NEVER;

TCP_COOKIE_PAIR_SIZE :: Posix_Api_Sockets.TCP_COOKIE_PAIR_SIZE;

TCP_COOKIE_TRANSACTIONS :: Posix_Api_Sockets.TCP_COOKIE_TRANSACTIONS;

TCP_CORK :: Posix_Api_Sockets.TCP_CORK;

TCP_DEFER_ACCEPT :: Posix_Api_Sockets.TCP_DEFER_ACCEPT;

TCP_FASTOPEN :: Posix_Api_Sockets.TCP_FASTOPEN;

TCP_FASTOPEN_CONNECT :: Posix_Api_Sockets.TCP_FASTOPEN_CONNECT;

TCP_FASTOPEN_KEY :: Posix_Api_Sockets.TCP_FASTOPEN_KEY;

TCP_FASTOPEN_NO_COOKIE :: Posix_Api_Sockets.TCP_FASTOPEN_NO_COOKIE;

TCP_INFO :: Posix_Api_Sockets.TCP_INFO;

TCP_INQ :: Posix_Api_Sockets.TCP_INQ;

TCP_KEEPCNT :: Posix_Api_Sockets.TCP_KEEPCNT;

TCP_KEEPIDLE :: Posix_Api_Sockets.TCP_KEEPIDLE;

TCP_KEEPINTVL :: Posix_Api_Sockets.TCP_KEEPINTVL;

TCP_LINGER2 :: Posix_Api_Sockets.TCP_LINGER2;

TCP_MAX_WINSHIFT :: Posix_Api_Sockets.TCP_MAX_WINSHIFT;

TCP_MAXSEG :: Posix_Api_Sockets.TCP_MAXSEG;

TCP_MAXWIN :: Posix_Api_Sockets.TCP_MAXWIN;

TCP_MD5SIG :: Posix_Api_Sockets.TCP_MD5SIG;

TCP_MD5SIG_EXT :: Posix_Api_Sockets.TCP_MD5SIG_EXT;

TCP_MD5SIG_FLAG_PREFIX :: Posix_Api_Sockets.TCP_MD5SIG_FLAG_PREFIX;

TCP_MD5SIG_MAXKEYLEN :: Posix_Api_Sockets.TCP_MD5SIG_MAXKEYLEN;

TCP_MSS :: Posix_Api_Sockets.TCP_MSS;

TCP_MSS_DEFAULT :: Posix_Api_Sockets.TCP_MSS_DEFAULT;

TCP_MSS_DESIRED :: Posix_Api_Sockets.TCP_MSS_DESIRED;

TCP_NODELAY :: Posix_Api_Sockets.TCP_NODELAY;

TCP_NOTSENT_LOWAT :: Posix_Api_Sockets.TCP_NOTSENT_LOWAT;

TCP_QUEUE_SEQ :: Posix_Api_Sockets.TCP_QUEUE_SEQ;

TCP_QUICKACK :: Posix_Api_Sockets.TCP_QUICKACK;

TCP_REPAIR :: Posix_Api_Sockets.TCP_REPAIR;

TCP_REPAIR_OFF :: Posix_Api_Sockets.TCP_REPAIR_OFF;

TCP_REPAIR_OFF_NO_WP :: Posix_Api_Sockets.TCP_REPAIR_OFF_NO_WP;

TCP_REPAIR_ON :: Posix_Api_Sockets.TCP_REPAIR_ON;

TCP_REPAIR_OPTIONS :: Posix_Api_Sockets.TCP_REPAIR_OPTIONS;

TCP_REPAIR_QUEUE :: Posix_Api_Sockets.TCP_REPAIR_QUEUE;

TCP_REPAIR_WINDOW :: Posix_Api_Sockets.TCP_REPAIR_WINDOW;

TCP_S_DATA_IN :: Posix_Api_Sockets.TCP_S_DATA_IN;

TCP_S_DATA_OUT :: Posix_Api_Sockets.TCP_S_DATA_OUT;

TCP_SAVE_SYN :: Posix_Api_Sockets.TCP_SAVE_SYN;

TCP_SAVED_SYN :: Posix_Api_Sockets.TCP_SAVED_SYN;

tcp_seq :: Posix_Api_Sockets.tcp_seq;

TCP_SYNCNT :: Posix_Api_Sockets.TCP_SYNCNT;

TCP_THIN_DUPACK :: Posix_Api_Sockets.TCP_THIN_DUPACK;

TCP_THIN_LINEAR_TIMEOUTS :: Posix_Api_Sockets.TCP_THIN_LINEAR_TIMEOUTS;

TCP_TIMESTAMP :: Posix_Api_Sockets.TCP_TIMESTAMP;

TCP_TX_DELAY :: Posix_Api_Sockets.TCP_TX_DELAY;

TCP_ULP :: Posix_Api_Sockets.TCP_ULP;

TCP_USER_TIMEOUT :: Posix_Api_Sockets.TCP_USER_TIMEOUT;

TCP_WINDOW_CLAMP :: Posix_Api_Sockets.TCP_WINDOW_CLAMP;

TCP_ZEROCOPY_RECEIVE :: Posix_Api_Sockets.TCP_ZEROCOPY_RECEIVE;

TCPI_OPT_ECN :: Posix_Api_Sockets.TCPI_OPT_ECN;

TCPI_OPT_ECN_SEEN :: Posix_Api_Sockets.TCPI_OPT_ECN_SEEN;

TCPI_OPT_SACK :: Posix_Api_Sockets.TCPI_OPT_SACK;

TCPI_OPT_SYN_DATA :: Posix_Api_Sockets.TCPI_OPT_SYN_DATA;

TCPI_OPT_TIMESTAMPS :: Posix_Api_Sockets.TCPI_OPT_TIMESTAMPS;

TCPI_OPT_WSCALE :: Posix_Api_Sockets.TCPI_OPT_WSCALE;

TCPOLEN_MAXSEG :: Posix_Api_Sockets.TCPOLEN_MAXSEG;

TCPOLEN_SACK_PERMITTED :: Posix_Api_Sockets.TCPOLEN_SACK_PERMITTED;

TCPOLEN_TIMESTAMP :: Posix_Api_Sockets.TCPOLEN_TIMESTAMP;

TCPOLEN_TSTAMP_APPA :: Posix_Api_Sockets.TCPOLEN_TSTAMP_APPA;

TCPOLEN_WINDOW :: Posix_Api_Sockets.TCPOLEN_WINDOW;

TCPOPT_EOL :: Posix_Api_Sockets.TCPOPT_EOL;

TCPOPT_MAXSEG :: Posix_Api_Sockets.TCPOPT_MAXSEG;

TCPOPT_NOP :: Posix_Api_Sockets.TCPOPT_NOP;

TCPOPT_SACK :: Posix_Api_Sockets.TCPOPT_SACK;

TCPOPT_SACK_PERMITTED :: Posix_Api_Sockets.TCPOPT_SACK_PERMITTED;

TCPOPT_TIMESTAMP :: Posix_Api_Sockets.TCPOPT_TIMESTAMP;

TCPOPT_TSTAMP_HDR :: Posix_Api_Sockets.TCPOPT_TSTAMP_HDR;

TCPOPT_WINDOW :: Posix_Api_Sockets.TCPOPT_WINDOW;

TH_ACK :: Posix_Api_Sockets.TH_ACK;

TH_FIN :: Posix_Api_Sockets.TH_FIN;

TH_PUSH :: Posix_Api_Sockets.TH_PUSH;

TH_RST :: Posix_Api_Sockets.TH_RST;

TH_SYN :: Posix_Api_Sockets.TH_SYN;

TH_URG :: Posix_Api_Sockets.TH_URG;

TRY_AGAIN :: Posix_Api_Sockets.TRY_AGAIN;
