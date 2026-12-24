# inventory

A gRPC service and its command line client: items in stock, with all four kinds of call over TLS.

```sh
jaic examples/inventory/main.jai -exe inventory
cd examples/inventory
../../inventory serve &
../../inventory put apple 5 0.5      # unary
../../inventory get apple
../../inventory watch a -n 2         # the server streams each change under a prefix
../../inventory import -n 100        # the client streams items and gets one summary
../../inventory adjust apple -d -2 -d -100   # both stream
../../inventory load -n 10           # many calls at once over one channel
```

The certificate in [certs/](certs) is self-signed for `localhost` and `127.0.0.1`, and its key is public: use it only to try the example. Make your own with:

```sh
openssl req -x509 -newkey ec -pkeyopt ec_paramgen_curve:prime256v1 -nodes -days 365 \
    -keyout key.pem -out cert.pem -subj /CN=localhost -addext 'subjectAltName=DNS:localhost,IP:127.0.0.1'
```

## Map

- [service/inventory.proto](service/inventory.proto): The schema. `#import "Extensions/Protobuf/Schema"` turns it into types and adapters at compile time, so there is no generated file and no build step.
- [service/server.jai](service/server.jai): The five methods, on `Extensions/Http` and `Extensions/Grpc`.
- [service/client.jai](service/client.jai): One `Grpc.Channel` and a procedure for each command.
- [main.jai](main.jai): The command line (`Extensions/Args`).
- [tests/](tests): `jacket test` in this folder. Each test starts a server on a free port and calls it over TLS.

## Calls and watchers

A unary method receives one request and sends one reply. A streaming side calls `send` or `receive` in a loop, and the client's `close_send` is how the server's loop ends. `finish` gives the call's status, which is the only sign that it worked.

A watcher is a channel of encoded events. A change is offered to it without waiting, so a slow watcher loses events instead of holding up the writers.

The server has one thread. No method waits between reading the store and changing it, so it needs no lock.

## Things to try

- Add a `Delete` method to the schema: the compiler asks for nothing until you set its handler, and calls to it answer `UNIMPLEMENTED`.
- Give a call a deadline with `Call_Options.deadline_ms` and watch a `watch` end with `DEADLINE_EXCEEDED`.
- Stop the server and run `get`.
- Keep the items in a file between runs.
