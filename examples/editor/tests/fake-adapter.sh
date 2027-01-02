#!/bin/sh
# A scripted debug adapter for tests/dap.jai and tests/debug-panes.jai: it speaks the Debug Adapter
# Protocol on its standard streams and pretends to debug a program.
#
#     fake-adapter.sh <scenario> <log> [source file] [first stopped line]
#
# Scenarios: `normal`, `no-build` (the launch fails), `no-adapter` (the first request fails), `dies`
# (the adapter ends while the program runs). Every request body goes into the log, one to a line.
scenario=$1
log=$2
source=${3:-/nowhere/main.jai}
line=${4:-3}
cr=$(printf '\r')

send() {
    printf 'Content-Length: %s\r\n\r\n%s' "${#1}" "$1"
}

answer() {
    send "{\"type\":\"response\",\"request_seq\":$seq,\"command\":\"$command\",\"success\":true,\"body\":$1}"
}

refuse() {
    send "{\"type\":\"response\",\"request_seq\":$seq,\"command\":\"$command\",\"success\":false,\"body\":{\"error\":{\"id\":1,\"format\":\"$1\"}}}"
}

event() {
    send "{\"type\":\"event\",\"event\":\"$1\",\"body\":$2}"
}

stopped() {
    event stopped "{\"reason\":\"$1\",\"threadId\":1,\"allThreadsStopped\":true}"
}

while IFS= read -r header; do
    length=${header#Content-Length: }
    length=${length%"$cr"}
    IFS= read -r _blank || exit 1
    body=$(dd bs=1 count="$length" 2>/dev/null)
    printf '%s\n' "$body" >>"$log"
    seq=${body#*\"seq\":}
    seq=${seq%%,*}
    command=${body#*\"command\":\"}
    command=${command%%\"*}

    case $command in
    initialize)
        if [ "$scenario" = no-adapter ]; then
            refuse 'no lldb-dap here: install it with apt install lldb-20'
            exit 1
        fi
        answer '{"supportsReadMemoryRequest":true}'
        ;;
    launch)
        if [ "$scenario" = no-build ]; then
            event output '{"category":"console","output":"main.jai:2: error: unknown name\n"}'
            refuse 'the build failed; the debug console has the compiler'\''s messages'
        else
            event output '{"category":"console","output":"built\n"}'
            # What lldb-dap says of itself as it starts.
            event output '{"category":"console","output":"To get started with the debug console try \"<variable>\".\nFor more information visit https://lldb.llvm.org/use/lldbdap.html#debug-console.\n"}'
            event output '{"category":"console","output":"Running preRunCommands:\n(lldb) breakpoint set --name __jaic_check_stop\nBreakpoint 1: where = main, address = 0x1\nExecutable binary set to '\''/t/main'\'' (x86_64-pc-linux-gnu).\nAttached to process 7.\n"}'
            answer '{}'
            event initialized '{}'
        fi
        ;;
    setBreakpoints)
        lines=$(printf '%s' "$body" | grep -o '"line":[0-9]*' | sed 's/.*/{"verified":true,&}/' | paste -sd, -)
        answer "{\"breakpoints\":[$lines]}"
        ;;
    configurationDone)
        answer '{}'
        if [ "$scenario" = dies ]; then
            echo 'the adapter crashed' >&2
            exit 1
        fi
        event output '{"category":"stdout","output":"hello\n"}'
        stopped breakpoint
        ;;
    threads)
        answer '{"threads":[{"id":1,"name":"main"}]}'
        ;;
    stackTrace)
        answer "{\"stackFrames\":[{\"id\":10,\"name\":\"main\",\"line\":$line,\"column\":1,\"source\":{\"path\":\"$source\"}},{\"id\":11,\"name\":\"start\",\"line\":1,\"column\":1}]}"
        ;;
    scopes)
        answer '{"scopes":[{"name":"Locals","variablesReference":100},{"name":"Registers","variablesReference":200,"presentationHint":"registers"}]}'
        ;;
    variables)
        case $body in
        *'"variablesReference":101'*)
            answer '{"variables":[{"name":"x","value":"3","type":"s64","variablesReference":0},{"name":"y","value":"4","type":"s64","variablesReference":0}]}'
            ;;
        *'"variablesReference":300'*)
            start=${body#*\"start\":}
            start=${start%%,*}
            answer "{\"variables\":[{\"name\":\"[$start]\",\"value\":\"0\",\"type\":\"s64\",\"variablesReference\":0}]}"
            ;;
        *)
            answer "{\"variables\":[{\"name\":\"point\",\"value\":\"{x = 3, y = 4}\",\"type\":\"Point\",\"variablesReference\":101},{\"name\":\"n\",\"value\":\"${n:-$line}\",\"type\":\"s64\",\"variablesReference\":0},{\"name\":\"big\",\"value\":\"[250]\",\"type\":\"[250] s64\",\"variablesReference\":300,\"indexedVariables\":250}]}"
            ;;
        esac
        ;;
    next | stepIn | stepOut)
        answer '{}'
        line=$((line + 1))
        stopped step
        ;;
    continue)
        answer '{"allThreadsContinued":true}'
        event output '{"category":"stdout","output":"done\n"}'
        event exited '{"exitCode":3}'
        event terminated '{}'
        ;;
    pause)
        answer '{}'
        stopped pause
        ;;
    setVariable)
        value=${body#*\"value\":\"}
        value=${value%%\"*}
        if [ "$value" = boom ]; then
            refuse 'boom is not a variable of this frame'
        else
            n=$value
            answer "{\"value\":\"$n\"}"
        fi
        ;;
    evaluate)
        case $body in
        *'"expression":"boom"'*) refuse 'boom is not a variable of this frame' ;;
        *'"expression":"point"'*) answer '{"result":"{x = 3, y = 4}","type":"Point","variablesReference":101}' ;;
        *) answer '{"result":"21","type":"s64","variablesReference":0}' ;;
        esac
        ;;
    disconnect)
        answer '{}'
        exit 0
        ;;
    *)
        refuse "unexpected $command"
        ;;
    esac
done
