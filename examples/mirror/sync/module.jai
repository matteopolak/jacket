// The engine of mirror: what a folder holds, the three-way plan, the peers that carry it out, the
// network protocol and the watcher. The command line (../main.jai) and the tests sit on top of it;
// they import it with `#import,dir "../sync"`.

#import "Basic";
#import "String";
#import "Sort";
#import "File_Watcher";
#import "Extensions/Digest";
F :: #import "Extensions/File";
Io :: #import "Extensions/Io";
Json :: #import "Extensions/Json";
Map :: #import "Extensions/Hash_Map";

using,only(for_expansion) Map;

#load "tree.jai";
#load "plan.jai";
#load "peer.jai";
#load "sync.jai";
#load "net.jai";
#load "watch.jai";
