// The inventory service: the schema, the server's five methods and the client's commands. The
// command line (../main.jai) and the tests use it with `#import,dir`.

#import "Basic";
#import "String";
Io :: #import "Extensions/Io";
Tls :: #import "Extensions/Tls";
Http :: #import "Extensions/Http";
Grpc :: #import "Extensions/Grpc";
Proto :: #import "Extensions/Protobuf";
F :: #import "Extensions/File";
Map :: #import "Extensions/Hash_Map";

using,only(for_expansion) Map;

// Types, encoders and client and server adapters, generated from the schema at compile time.
Api :: #import "Extensions/Protobuf/Schema"(GRPC = true, PATH = Proto.beside("inventory.proto"));

Service :: Api.inv.Inventory;

#load "server.jai";
#load "client.jai";
