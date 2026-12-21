// Binding names written by hand beside the generated declarations: the Foundation and AppKit classes and the
// framework types they use.
//
// The Objective-C runtime (types, `objc_msgSend` and the calls that look up and register classes) is generated:
// `internal/bindings/objc-sdk`. The Foundation and AppKit classes below are not generated from the library's published
// headers yet: tools/bindings/generator/generate.py does not cover them (docs/maintainers/tools/native-bindings.md).

#scope_file
ptrdiff_t :: s64;

Native_Memory :: #import "internal/bindings/native";
Binding_Objc :: #import "internal/objc-runtime";

binding_objc_class :: Binding_Objc.objc_getClass;
binding_objc_selector :: Binding_Objc.sel_registerName;
binding_objc_send :: Runtime.objc_msgSend;

#import "internal/libc";

binding_abort :: c_abort;

#if CPU == .X64 {
    binding_objc_send_stret :: Runtime.objc_msgSend_stret;
}

foundation_link :: #library,system,link_always "Foundation"; @native(external)
quartzcore_link :: #library,system,link_always "QuartzCore"; @native(external)
#scope_export

using Runtime :: #import "internal/bindings/objc-sdk";

// Types and layouts

CALayer :: struct {
    using nsobject: NSObject;
}

CGSize :: struct {
    width: CGFloat;
    height: CGFloat;
}

using NSActivityOptions :: enum u64 {
    NSActivityIdleDisplaySleepDisabled :: 1099511627776;
    NSActivityIdleSystemSleepDisabled :: 1048576;
    NSActivitySuddenTerminationDisabled :: 16384;
    NSActivityAutomaticTerminationDisabled :: 32768;
    NSActivityUserInitiated :: 16777215;
    NSActivityUserInitiatedAllowingIdleSystemSleep :: 15728639;
    NSActivityBackground :: 255;
    NSActivityLatencyCritical :: 1095216660480;
}

NSArray :: struct(Object_Type: Type) {
    using #as super: NSObject;

    arrayWithObject :: (obj: Object_Type) -> *NSArray(Object_Type) {
        Send :: #type (receiver: *void, op: *void, a0: type_of(obj)) -> *NSArray(Object_Type) #c_call;
        send: Send;

        #if CPU == .X64 && size_of(*NSArray(Object_Type)) > 16 {
            send = cast(Send) binding_objc_send_stret;
        } else {
            send = cast(Send) binding_objc_send;
        }

        return send(binding_objc_class("NSArray"), binding_objc_selector("arrayWithObject:"), obj);
    }
    arrayWithObjects :: (objs: *Object_Type, count: NSUInteger) -> *NSArray(Object_Type) {
        Send :: #type (receiver: *void, op: *void, a0: type_of(objs), a1: type_of(count)) -> *NSArray(Object_Type) #c_call;
        send: Send;

        #if CPU == .X64 && size_of(*NSArray(Object_Type)) > 16 {
            send = cast(Send) binding_objc_send_stret;
        } else {
            send = cast(Send) binding_objc_send;
        }

        return send(binding_objc_class("NSArray"), binding_objc_selector("arrayWithObjects:count:"), objs, count);
    }

    containsObject :: (self: *NSArray(Object_Type), anObject: Object_Type) -> BOOL {
        Send :: #type (receiver: *void, op: *void, a0: type_of(anObject)) -> BOOL #c_call;
        send: Send;

        #if CPU == .X64 && size_of(BOOL) > 16 {
            send = cast(Send) binding_objc_send_stret;
        } else {
            send = cast(Send) binding_objc_send;
        }

        return send(cast(*void) self, binding_objc_selector("containsObject:"), anObject);
    }

    objectAtIndex :: (self: *NSArray(Object_Type), index: NSUInteger) -> Object_Type {
        Send :: #type (receiver: *void, op: *void, a0: type_of(index)) -> Object_Type #c_call;
        send: Send;

        #if CPU == .X64 && size_of(Object_Type) > 16 {
            send = cast(Send) binding_objc_send_stret;
        } else {
            send = cast(Send) binding_objc_send;
        }

        return send(cast(*void) self, binding_objc_selector("objectAtIndex:"), index);
    }

    count :: (self: *NSArray(Object_Type)) -> NSUInteger {
        Send :: #type (receiver: *void, op: *void) -> NSUInteger #c_call;
        send: Send;

        #if CPU == .X64 && size_of(NSUInteger) > 16 {
            send = cast(Send) binding_objc_send_stret;
        } else {
            send = cast(Send) binding_objc_send;
        }

        return send(cast(*void) self, binding_objc_selector("count"));
    }
}

NSAutoreleasePool :: struct {
    using #as super: NSObject;

    drain :: (self: *NSAutoreleasePool) {
        Send :: #type (receiver: *void, op: *void) -> void #c_call;
        send: Send;
        send = cast(Send) binding_objc_send;
        send(cast(*void) self, binding_objc_selector("drain"));
    }

    showPools :: () {
        Send :: #type (receiver: *void, op: *void) -> void #c_call;
        send: Send;
        send = cast(Send) binding_objc_send;
        send(binding_objc_class("NSAutoreleasePool"), binding_objc_selector("showPools"));
    }
}

NSBundle :: struct {
    using #as super: NSObject;

    resourcePath :: (self: *NSBundle) -> *NSString {
        Send :: #type (receiver: *void, op: *void) -> *NSString #c_call;
        send: Send;

        #if CPU == .X64 && size_of(*NSString) > 16 {
            send = cast(Send) binding_objc_send_stret;
        } else {
            send = cast(Send) binding_objc_send;
        }

        return send(cast(*void) self, binding_objc_selector("resourcePath"));
    }

    mainBundle :: () -> *NSBundle {
        Send :: #type (receiver: *void, op: *void) -> *NSBundle #c_call;
        send: Send;

        #if CPU == .X64 && size_of(*NSBundle) > 16 {
            send = cast(Send) binding_objc_send_stret;
        } else {
            send = cast(Send) binding_objc_send;
        }

        return send(binding_objc_class("NSBundle"), binding_objc_selector("mainBundle"));
    }
}

NSData :: struct {
    using #as super: NSObject;

    bytes :: (self: *NSData) -> *void {
        Send :: #type (receiver: *void, op: *void) -> *void #c_call;
        send: Send;

        #if CPU == .X64 && size_of(*void) > 16 {
            send = cast(Send) binding_objc_send_stret;
        } else {
            send = cast(Send) binding_objc_send;
        }

        return send(cast(*void) self, binding_objc_selector("bytes"));
    }

    length :: (self: *NSData) -> NSUInteger {
        Send :: #type (receiver: *void, op: *void) -> NSUInteger #c_call;
        send: Send;

        #if CPU == .X64 && size_of(NSUInteger) > 16 {
            send = cast(Send) binding_objc_send_stret;
        } else {
            send = cast(Send) binding_objc_send;
        }

        return send(cast(*void) self, binding_objc_selector("length"));
    }
}

NSDate :: struct {
    using #as super: NSObject;

    distantPast :: () -> *NSDate {
        Send :: #type (receiver: *void, op: *void) -> *NSDate #c_call;
        send: Send;

        #if CPU == .X64 && size_of(*NSDate) > 16 {
            send = cast(Send) binding_objc_send_stret;
        } else {
            send = cast(Send) binding_objc_send;
        }

        return send(binding_objc_class("NSDate"), binding_objc_selector("distantPast"));
    }

    distantFuture :: () -> *NSDate {
        Send :: #type (receiver: *void, op: *void) -> *NSDate #c_call;
        send: Send;

        #if CPU == .X64 && size_of(*NSDate) > 16 {
            send = cast(Send) binding_objc_send_stret;
        } else {
            send = cast(Send) binding_objc_send;
        }

        return send(binding_objc_class("NSDate"), binding_objc_selector("distantFuture"));
    }
}

NSDictionary :: struct(key: Type, value: Type) {
    using #as super: NSObject;
}

NSNumber :: struct {
    using #as super: NSObject;
}

NSError :: struct {
    using #as super: NSObject;

    localizedDescription :: (self: *NSError) -> *NSString {
        Send :: #type (receiver: *void, op: *void) -> *NSString #c_call;
        send: Send;

        #if CPU == .X64 && size_of(*NSString) > 16 {
            send = cast(Send) binding_objc_send_stret;
        } else {
            send = cast(Send) binding_objc_send;
        }

        return send(cast(*void) self, binding_objc_selector("localizedDescription"));
    }
}

NSFileManager :: struct {
    using #as super: NSObject;

    defaultManager :: () -> *NSFileManager {
        Send :: #type (receiver: *void, op: *void) -> *NSFileManager #c_call;
        send: Send;

        #if CPU == .X64 && size_of(*NSFileManager) > 16 {
            send = cast(Send) binding_objc_send_stret;
        } else {
            send = cast(Send) binding_objc_send;
        }

        return send(binding_objc_class("NSFileManager"), binding_objc_selector("defaultManager"));
    }

    URLForDirectory :: (self: *NSFileManager, dir: NSSearchPathDirectory, inDomain: NSSearchPathDomainMask, appropriateForURL: *NSURL, create: BOOL, error: **NSError) -> *NSURL {
        Send :: #type (receiver: *void, op: *void, a0: type_of(dir), a1: type_of(inDomain), a2: type_of(appropriateForURL), a3: type_of(create), a4: type_of(error)) -> *NSURL #c_call;
        send: Send;

        #if CPU == .X64 && size_of(*NSURL) > 16 {
            send = cast(Send) binding_objc_send_stret;
        } else {
            send = cast(Send) binding_objc_send;
        }

        return send(cast(*void) self, binding_objc_selector("URLForDirectory:inDomain:appropriateForURL:create:error:"), dir, inDomain, appropriateForURL, create, error);
    }
}

NSHost :: struct {
    using #as super: NSObject;

    currentHost :: () -> *NSHost {
        Send :: #type (receiver: *void, op: *void) -> *NSHost #c_call;
        send: Send;

        #if CPU == .X64 && size_of(*NSHost) > 16 {
            send = cast(Send) binding_objc_send_stret;
        } else {
            send = cast(Send) binding_objc_send;
        }

        return send(binding_objc_class("NSHost"), binding_objc_selector("currentHost"));
    }

    localizedName :: (self: *NSHost) -> *NSString {
        Send :: #type (receiver: *void, op: *void) -> *NSString #c_call;
        send: Send;

        #if CPU == .X64 && size_of(*NSString) > 16 {
            send = cast(Send) binding_objc_send_stret;
        } else {
            send = cast(Send) binding_objc_send;
        }

        return send(cast(*void) self, binding_objc_selector("localizedName"));
    }
}

NSNotification :: struct {
    using #as super: NSObject;

    object :: (self: *NSNotification) -> *NSObject {
        Send :: #type (receiver: *void, op: *void) -> *NSObject #c_call;
        send: Send;

        #if CPU == .X64 && size_of(*NSObject) > 16 {
            send = cast(Send) binding_objc_send_stret;
        } else {
            send = cast(Send) binding_objc_send;
        }

        return send(cast(*void) self, binding_objc_selector("object"));
    }
}

NSNotificationCenter :: struct {
    using #as super: NSObject;

    defaultCenter :: () -> *NSNotificationCenter {
        Send :: #type (receiver: *void, op: *void) -> *NSNotificationCenter #c_call;
        send: Send;

        #if CPU == .X64 && size_of(*NSNotificationCenter) > 16 {
            send = cast(Send) binding_objc_send_stret;
        } else {
            send = cast(Send) binding_objc_send;
        }

        return send(binding_objc_class("NSNotificationCenter"), binding_objc_selector("defaultCenter"));
    }

    addObserver :: (self: *NSNotificationCenter, observer: id, selector: Selector, name: NSNotificationName, object: id) {
        Send :: #type (receiver: *void, op: *void, a0: type_of(observer), a1: type_of(selector), a2: type_of(name), a3: type_of(object)) -> void #c_call;
        send: Send;
        send = cast(Send) binding_objc_send;
        send(cast(*void) self, binding_objc_selector("addObserver:selector:name:object:"), observer, selector, name, object);
    }
}

// The root of the classes below: an `objc_object`, so a pointer to any class passes as an `id`.
NSObject :: struct {
    using #as object: objc_object;
}

NSOperatingSystemVersion :: struct {
    majorVersion: NSInteger;
    minorVersion: NSInteger;
    patchVersion: NSInteger;
}

NSPoint :: struct {
    x: CGFloat;
    y: CGFloat;
}

NSProcessInfo :: struct {
    using nsobject: NSObject;
    _environment: *NSDictionary(*NSString, *NSString);
    _arguments: *NSArray(*NSString);
    _hostName: *NSString;
    _name: *NSString;
    automaticTerminationOptOutCounter: NSInteger;

    operatingSystem :: (self: *NSProcessInfo) -> NSUInteger {
        Send :: #type (receiver: *void, op: *void) -> NSUInteger #c_call;
        send: Send;

        #if CPU == .X64 && size_of(NSUInteger) > 16 {
            send = cast(Send) binding_objc_send_stret;
        } else {
            send = cast(Send) binding_objc_send;
        }

        return send(cast(*void) self, binding_objc_selector("operatingSystem"));
    }

    operatingSystemName :: (self: *NSProcessInfo) -> *NSString {
        Send :: #type (receiver: *void, op: *void) -> *NSString #c_call;
        send: Send;

        #if CPU == .X64 && size_of(*NSString) > 16 {
            send = cast(Send) binding_objc_send_stret;
        } else {
            send = cast(Send) binding_objc_send;
        }

        return send(cast(*void) self, binding_objc_selector("operatingSystemName"));
    }

    isOperatingSystemAtLeastVersion :: (self: *NSProcessInfo, version: NSOperatingSystemVersion) -> BOOL {
        Send :: #type (receiver: *void, op: *void, a0: type_of(version)) -> BOOL #c_call;
        send: Send;

        #if CPU == .X64 && size_of(BOOL) > 16 {
            send = cast(Send) binding_objc_send_stret;
        } else {
            send = cast(Send) binding_objc_send;
        }

        return send(cast(*void) self, binding_objc_selector("isOperatingSystemAtLeastVersion:"), version);
    }

    disableSuddenTermination :: (self: *NSProcessInfo) -> () {
        Send :: #type (receiver: *void, op: *void) -> () #c_call;
        send: Send;
        send = cast(Send) binding_objc_send;
        send(cast(*void) self, binding_objc_selector("disableSuddenTermination"));
    }

    enableSuddenTermination :: (self: *NSProcessInfo) -> () {
        Send :: #type (receiver: *void, op: *void) -> () #c_call;
        send: Send;
        send = cast(Send) binding_objc_send;
        send(cast(*void) self, binding_objc_selector("enableSuddenTermination"));
    }

    disableAutomaticTermination :: (self: *NSProcessInfo, reason: *NSString) -> () {
        Send :: #type (receiver: *void, op: *void, a0: type_of(reason)) -> () #c_call;
        send: Send;
        send = cast(Send) binding_objc_send;
        send(cast(*void) self, binding_objc_selector("disableAutomaticTermination:"), reason);
    }

    enableAutomaticTermination :: (self: *NSProcessInfo, reason: *NSString) -> () {
        Send :: #type (receiver: *void, op: *void, a0: type_of(reason)) -> () #c_call;
        send: Send;
        send = cast(Send) binding_objc_send;
        send(cast(*void) self, binding_objc_selector("enableAutomaticTermination:"), reason);
    }

    processInfo :: () -> *NSProcessInfo {
        Send :: #type (receiver: *void, op: *void) -> *NSProcessInfo #c_call;
        send: Send;

        #if CPU == .X64 && size_of(*NSProcessInfo) > 16 {
            send = cast(Send) binding_objc_send_stret;
        } else {
            send = cast(Send) binding_objc_send;
        }

        return send(binding_objc_class("NSProcessInfo"), binding_objc_selector("processInfo"));
    }

    environment :: (self: *NSProcessInfo) -> *NSDictionary {
        Send :: #type (receiver: *void, op: *void) -> *NSDictionary #c_call;
        send: Send;

        #if CPU == .X64 && size_of(*NSDictionary) > 16 {
            send = cast(Send) binding_objc_send_stret;
        } else {
            send = cast(Send) binding_objc_send;
        }

        return send(cast(*void) self, binding_objc_selector("environment"));
    }

    arguments :: (self: *NSProcessInfo) -> *NSArray(*NSString) {
        Send :: #type (receiver: *void, op: *void) -> *NSArray(*NSString) #c_call;
        send: Send;

        #if CPU == .X64 && size_of(*NSArray(*NSString)) > 16 {
            send = cast(Send) binding_objc_send_stret;
        } else {
            send = cast(Send) binding_objc_send;
        }

        return send(cast(*void) self, binding_objc_selector("arguments"));
    }

    hostName :: (self: *NSProcessInfo) -> *NSString {
        Send :: #type (receiver: *void, op: *void) -> *NSString #c_call;
        send: Send;

        #if CPU == .X64 && size_of(*NSString) > 16 {
            send = cast(Send) binding_objc_send_stret;
        } else {
            send = cast(Send) binding_objc_send;
        }

        return send(cast(*void) self, binding_objc_selector("hostName"));
    }

    processName :: (self: *NSProcessInfo) -> *NSString {
        Send :: #type (receiver: *void, op: *void) -> *NSString #c_call;
        send: Send;

        #if CPU == .X64 && size_of(*NSString) > 16 {
            send = cast(Send) binding_objc_send_stret;
        } else {
            send = cast(Send) binding_objc_send;
        }

        return send(cast(*void) self, binding_objc_selector("processName"));
    }

    setProcessName :: (self: *NSProcessInfo, processName: *NSString) -> () {
        Send :: #type (receiver: *void, op: *void, a0: type_of(processName)) -> () #c_call;
        send: Send;
        send = cast(Send) binding_objc_send;
        send(cast(*void) self, binding_objc_selector("setProcessName:"), processName);
    }

    processIdentifier :: (self: *NSProcessInfo) -> s32 {
        Send :: #type (receiver: *void, op: *void) -> s32 #c_call;
        send: Send;

        #if CPU == .X64 && size_of(s32) > 16 {
            send = cast(Send) binding_objc_send_stret;
        } else {
            send = cast(Send) binding_objc_send;
        }

        return send(cast(*void) self, binding_objc_selector("processIdentifier"));
    }

    globallyUniqueString :: (self: *NSProcessInfo) -> *NSString {
        Send :: #type (receiver: *void, op: *void) -> *NSString #c_call;
        send: Send;

        #if CPU == .X64 && size_of(*NSString) > 16 {
            send = cast(Send) binding_objc_send_stret;
        } else {
            send = cast(Send) binding_objc_send;
        }

        return send(cast(*void) self, binding_objc_selector("globallyUniqueString"));
    }

    operatingSystemVersionString :: (self: *NSProcessInfo) -> *NSString {
        Send :: #type (receiver: *void, op: *void) -> *NSString #c_call;
        send: Send;

        #if CPU == .X64 && size_of(*NSString) > 16 {
            send = cast(Send) binding_objc_send_stret;
        } else {
            send = cast(Send) binding_objc_send;
        }

        return send(cast(*void) self, binding_objc_selector("operatingSystemVersionString"));
    }

    operatingSystemVersion :: (self: *NSProcessInfo) -> NSOperatingSystemVersion {
        Send :: #type (receiver: *void, op: *void) -> NSOperatingSystemVersion #c_call;
        send: Send;

        #if CPU == .X64 && size_of(NSOperatingSystemVersion) > 16 {
            send = cast(Send) binding_objc_send_stret;
        } else {
            send = cast(Send) binding_objc_send;
        }

        return send(cast(*void) self, binding_objc_selector("operatingSystemVersion"));
    }

    processorCount :: (self: *NSProcessInfo) -> NSUInteger {
        Send :: #type (receiver: *void, op: *void) -> NSUInteger #c_call;
        send: Send;

        #if CPU == .X64 && size_of(NSUInteger) > 16 {
            send = cast(Send) binding_objc_send_stret;
        } else {
            send = cast(Send) binding_objc_send;
        }

        return send(cast(*void) self, binding_objc_selector("processorCount"));
    }

    activeProcessorCount :: (self: *NSProcessInfo) -> NSUInteger {
        Send :: #type (receiver: *void, op: *void) -> NSUInteger #c_call;
        send: Send;

        #if CPU == .X64 && size_of(NSUInteger) > 16 {
            send = cast(Send) binding_objc_send_stret;
        } else {
            send = cast(Send) binding_objc_send;
        }

        return send(cast(*void) self, binding_objc_selector("activeProcessorCount"));
    }

    physicalMemory :: (self: *NSProcessInfo) -> u64 {
        Send :: #type (receiver: *void, op: *void) -> u64 #c_call;
        send: Send;

        #if CPU == .X64 && size_of(u64) > 16 {
            send = cast(Send) binding_objc_send_stret;
        } else {
            send = cast(Send) binding_objc_send;
        }

        return send(cast(*void) self, binding_objc_selector("physicalMemory"));
    }

    systemUptime :: (self: *NSProcessInfo) -> NSTimeInterval {
        Send :: #type (receiver: *void, op: *void) -> NSTimeInterval #c_call;
        send: Send;

        #if CPU == .X64 && size_of(NSTimeInterval) > 16 {
            send = cast(Send) binding_objc_send_stret;
        } else {
            send = cast(Send) binding_objc_send;
        }

        return send(cast(*void) self, binding_objc_selector("systemUptime"));
    }

    automaticTerminationSupportEnabled :: (self: *NSProcessInfo) -> BOOL {
        Send :: #type (receiver: *void, op: *void) -> BOOL #c_call;
        send: Send;

        #if CPU == .X64 && size_of(BOOL) > 16 {
            send = cast(Send) binding_objc_send_stret;
        } else {
            send = cast(Send) binding_objc_send;
        }

        return send(cast(*void) self, binding_objc_selector("automaticTerminationSupportEnabled"));
    }

    setAutomaticTerminationSupportEnabled :: (self: *NSProcessInfo, automaticTerminationSupportEnabled: BOOL) -> () {
        Send :: #type (receiver: *void, op: *void, a0: type_of(automaticTerminationSupportEnabled)) -> () #c_call;
        send: Send;
        send = cast(Send) binding_objc_send;
        send(cast(*void) self, binding_objc_selector("setAutomaticTerminationSupportEnabled:"), automaticTerminationSupportEnabled);
    }

}

using NSProcessInfoThermalState :: enum NSInteger {
    NSProcessInfoThermalStateNominal :: 0;
    NSProcessInfoThermalStateFair :: 1;
    NSProcessInfoThermalStateSerious :: 2;
    NSProcessInfoThermalStateCritical :: 3;
}

NSRange :: struct {
    location: NSUInteger;
    length: NSUInteger;
}

NSRect :: struct {
    origin: NSPoint;
    size: NSSize;
}

NSRunLoop :: struct {
    using #as super: NSObject;

    currentRunLoop :: () -> *NSRunLoop {
        Send :: #type (receiver: *void, op: *void) -> *NSRunLoop #c_call;
        send: Send;

        #if CPU == .X64 && size_of(*NSRunLoop) > 16 {
            send = cast(Send) binding_objc_send_stret;
        } else {
            send = cast(Send) binding_objc_send;
        }

        return send(binding_objc_class("NSRunLoop"), binding_objc_selector("currentRunLoop"));
    }

    run :: (self: *NSRunLoop) {
        Send :: #type (receiver: *void, op: *void) -> void #c_call;
        send: Send;
        send = cast(Send) binding_objc_send;
        send(cast(*void) self, binding_objc_selector("run"));
    }
}

using NSSearchPathDirectory :: enum NSUInteger {
    NSApplicationDirectory :: 1;
    NSDemoApplicationDirectory;
    NSDeveloperApplicationDirectory;
    NSAdminApplicationDirectory;
    NSLibraryDirectory;
    NSDeveloperDirectory;
    NSUserDirectory;
    NSDocumentationDirectory;
    NSDocumentDirectory;
    NSCoreServiceDirectory;
    NSAutosavedInformationDirectory :: 11;
    NSDesktopDirectory :: 12;
    NSCachesDirectory :: 13;
    NSApplicationSupportDirectory :: 14;
    NSDownloadsDirectory :: 15;
    NSInputMethodsDirectory :: 16;
    NSMoviesDirectory :: 17;
    NSMusicDirectory :: 18;
    NSPicturesDirectory :: 19;
    NSPrinterDescriptionDirectory :: 20;
    NSSharedPublicDirectory :: 21;
    NSPreferencePanesDirectory :: 22;
    NSApplicationScriptsDirectory :: 23;
    NSItemReplacementDirectory :: 99;
    NSAllApplicationsDirectory :: 100;
    NSAllLibrariesDirectory :: 101;
    NSTrashDirectory :: 102;
}

using NSSearchPathDomainMask :: enum_flags NSUInteger {
    NSUserDomainMask :: 1;
    NSLocalDomainMask :: 2;
    NSNetworkDomainMask :: 4;
    NSSystemDomainMask :: 8;
    NSAllDomainsMask :: 0x0ffff;
}

NSString :: struct {
    using #as super: NSObject;

    initWithBytes :: (self: *NSString, bytes: *void, length: NSUInteger, encoding: NSStringEncoding) -> *NSString {
        Send :: #type (receiver: *void, op: *void, a0: type_of(bytes), a1: type_of(length), a2: type_of(encoding)) -> *NSString #c_call;
        send: Send;

        #if CPU == .X64 && size_of(*NSString) > 16 {
            send = cast(Send) binding_objc_send_stret;
        } else {
            send = cast(Send) binding_objc_send;
        }

        return send(cast(*void) self, binding_objc_selector("initWithBytes:length:encoding:"), bytes, length, encoding);
    }

    UTF8String :: (self: *NSString) -> *u8 {
        Send :: #type (receiver: *void, op: *void) -> *u8 #c_call;
        send: Send;

        #if CPU == .X64 && size_of(*u8) > 16 {
            send = cast(Send) binding_objc_send_stret;
        } else {
            send = cast(Send) binding_objc_send;
        }

        return send(cast(*void) self, binding_objc_selector("UTF8String"));
    }

    dataUsingEncoding :: (self: *NSString, encoding: NSStringEncoding, allowLossyConversion := NO) -> *NSData {
        Send :: #type (receiver: *void, op: *void, a0: type_of(encoding), a1: type_of(allowLossyConversion)) -> *NSData #c_call;
        send: Send;

        #if CPU == .X64 && size_of(*NSData) > 16 {
            send = cast(Send) binding_objc_send_stret;
        } else {
            send = cast(Send) binding_objc_send;
        }

        return send(cast(*void) self, binding_objc_selector("dataUsingEncoding:allowLossyConversion:"), encoding, allowLossyConversion);
    }

    stringByExpandingTildeInPath :: (self: *NSString) -> *NSString {
        Send :: #type (receiver: *void, op: *void) -> *NSString #c_call;
        send: Send;

        #if CPU == .X64 && size_of(*NSString) > 16 {
            send = cast(Send) binding_objc_send_stret;
        } else {
            send = cast(Send) binding_objc_send;
        }

        return send(cast(*void) self, binding_objc_selector("stringByExpandingTildeInPath"));
    }

    length :: (self: *NSString) -> NSUInteger {
        Send :: #type (receiver: *void, op: *void) -> NSUInteger #c_call;
        send: Send;

        #if CPU == .X64 && size_of(NSUInteger) > 16 {
            send = cast(Send) binding_objc_send_stret;
        } else {
            send = cast(Send) binding_objc_send;
        }

        return send(cast(*void) self, binding_objc_selector("length"));
    }

    initWithString :: (self: *NSString, str: string) -> *NSString {
        return initWithBytes(self, str.data, cast(NSUInteger) str.count, NSUTF8StringEncoding);
    }

    getTempString :: (str: string) -> *NSString {
        object := cast(*NSString) objc_alloc(objc_getClass("NSString"));
        object = initWithBytes(object, str.data, cast(NSUInteger) str.count, NSUTF8StringEncoding);
        return cast(*NSString) autorelease(object);
    }
}

NSThread :: struct {
    _nsobject: NSObject;

    detachNewThreadSelectorToTargetWithObject :: (sel: Selector, toTarget: id, withObject: id) {
        Send :: #type (receiver: *void, op: *void, a0: type_of(sel), a1: type_of(toTarget), a2: type_of(withObject)) -> void #c_call;
        send: Send;
        send = cast(Send) binding_objc_send;
        send(binding_objc_class("NSThread"), binding_objc_selector("detachNewThreadSelector:toTarget:withObject:"), sel, toTarget, withObject);
    }

    isMultiThreaded :: () -> BOOL {
        Send :: #type (receiver: *void, op: *void) -> BOOL #c_call;
        send: Send;

        #if CPU == .X64 && size_of(BOOL) > 16 {
            send = cast(Send) binding_objc_send_stret;
        } else {
            send = cast(Send) binding_objc_send;
        }

        return send(binding_objc_class("NSThread"), binding_objc_selector("isMultiThreaded"));
    }
}

NSTimer :: struct {
    using #as super: NSObject;

    scheduledTimerWithTimeInterval :: (interval: NSTimeInterval, target: id, selector: Selector, userInfo: id, repeats: BOOL) -> *NSTimer {
        Send :: #type (receiver: *void, op: *void, a0: type_of(interval), a1: type_of(target), a2: type_of(selector), a3: type_of(userInfo), a4: type_of(repeats)) -> *NSTimer #c_call;
        send: Send;

        #if CPU == .X64 && size_of(*NSTimer) > 16 {
            send = cast(Send) binding_objc_send_stret;
        } else {
            send = cast(Send) binding_objc_send;
        }

        return send(binding_objc_class("NSTimer"), binding_objc_selector("scheduledTimerWithTimeInterval:target:selector:userInfo:repeats:"), interval, target, selector, userInfo, repeats);
    }
}

NSURL :: struct {
    using #as super: NSObject;

    URLWithString :: (str: *NSString) -> *NSURL {
        Send :: #type (receiver: *void, op: *void, a0: type_of(str)) -> *NSURL #c_call;
        send: Send;

        #if CPU == .X64 && size_of(*NSURL) > 16 {
            send = cast(Send) binding_objc_send_stret;
        } else {
            send = cast(Send) binding_objc_send;
        }

        return send(binding_objc_class("NSURL"), binding_objc_selector("URLWithString:"), str);
    }

    fileURLWithPath :: (path: *NSString) -> *NSURL {
        Send :: #type (receiver: *void, op: *void, a0: type_of(path)) -> *NSURL #c_call;
        send: Send;

        #if CPU == .X64 && size_of(*NSURL) > 16 {
            send = cast(Send) binding_objc_send_stret;
        } else {
            send = cast(Send) binding_objc_send;
        }

        return send(binding_objc_class("NSURL"), binding_objc_selector("fileURLWithPath:"), path);
    }

    fileURLWithPath :: (path: *NSString, isDirectory: BOOL) -> *NSURL {
        Send :: #type (receiver: *void, op: *void, a0: type_of(path), a1: type_of(isDirectory)) -> *NSURL #c_call;
        send: Send;

        #if CPU == .X64 && size_of(*NSURL) > 16 {
            send = cast(Send) binding_objc_send_stret;
        } else {
            send = cast(Send) binding_objc_send;
        }

        return send(binding_objc_class("NSURL"), binding_objc_selector("fileURLWithPath:isDirectory:"), path, isDirectory);
    }

    path :: (self: *NSURL) -> *NSString {
        Send :: #type (receiver: *void, op: *void) -> *NSString #c_call;
        send: Send;

        #if CPU == .X64 && size_of(*NSString) > 16 {
            send = cast(Send) binding_objc_send_stret;
        } else {
            send = cast(Send) binding_objc_send;
        }

        return send(cast(*void) self, binding_objc_selector("path"));
    }

    URLByDeletingLastPathComponent :: (self: *NSURL) -> *NSURL {
        Send :: #type (receiver: *void, op: *void) -> *NSURL #c_call;
        send: Send;

        #if CPU == .X64 && size_of(*NSURL) > 16 {
            send = cast(Send) binding_objc_send_stret;
        } else {
            send = cast(Send) binding_objc_send;
        }

        return send(cast(*void) self, binding_objc_selector("URLByDeletingLastPathComponent"));
    }

    hasDirectoryPath :: (self: *NSURL) -> BOOL {
        Send :: #type (receiver: *void, op: *void) -> BOOL #c_call;
        send: Send;

        #if CPU == .X64 && size_of(BOOL) > 16 {
            send = cast(Send) binding_objc_send_stret;
        } else {
            send = cast(Send) binding_objc_send;
        }

        return send(cast(*void) self, binding_objc_selector("hasDirectoryPath"));
    }

    URLByAppendingPathComponent :: (self: *NSURL, comp: *NSString) -> *NSURL {
        Send :: #type (receiver: *void, op: *void, a0: type_of(comp)) -> *NSURL #c_call;
        send: Send;

        #if CPU == .X64 && size_of(*NSURL) > 16 {
            send = cast(Send) binding_objc_send_stret;
        } else {
            send = cast(Send) binding_objc_send;
        }

        return send(cast(*void) self, binding_objc_selector("URLByAppendingPathComponent:"), comp);
    }

    lastPathComponent :: (self: *NSURL) -> *NSString {
        Send :: #type (receiver: *void, op: *void) -> *NSString #c_call;
        send: Send;

        #if CPU == .X64 && size_of(*NSString) > 16 {
            send = cast(Send) binding_objc_send_stret;
        } else {
            send = cast(Send) binding_objc_send;
        }

        return send(cast(*void) self, binding_objc_selector("lastPathComponent"));
    }
}

#if CPU == .X64 {
    objc_cache :: struct {
        mask: u32;
        occupied: u32;
        buckets: [1] Method;
    }

}

#if CPU == .ARM64 {
    objc_cache :: struct {
        mask: u32;
        occupied: u32;
        buckets: [1] Method;
    }

}

#if CPU == .X64 {
    objc_ivar_list :: struct {
        ivar_count: s32;

        space: s32;

        ivar_list: [1] objc_ivar;
    }

}

#if CPU == .ARM64 {
    objc_ivar_list :: struct {
        ivar_count: s32;

        space: s32;

        ivar_list: [1] objc_ivar;
    }

}

#if CPU == .X64 {
    objc_method_description_list :: struct {
        count: s32;
        list: [1] objc_method_description;
    }

}

#if CPU == .ARM64 {
    objc_method_description_list :: struct {
        count: s32;
        list: [1] objc_method_description;
    }

}

#if CPU == .X64 {
    objc_module :: struct {
        version: u64;
        size: u64;
        name: *u8;
        symtab: Symtab;
    }

}

#if CPU == .ARM64 {
    objc_module :: struct {
        version: u64;
        size: u64;
        name: *u8;
        symtab: Symtab;
    }

}

#if CPU == .X64 {
    objc_protocol_list :: struct {
        next: *objc_protocol_list;
        count: s64;
        list: [1] *Protocol;
    }

}

#if CPU == .ARM64 {
    objc_protocol_list :: struct {
        next: *objc_protocol_list;
        count: s64;
        list: [1] *Protocol;
    }

}

#if CPU == .X64 {
    objc_symtab :: struct {
        sel_ref_cnt: u64;
        refs: *SEL;
        cls_def_cnt: u16;
        cat_def_cnt: u16;
        defs: [1] *void;
    }

}

#if CPU == .ARM64 {
    objc_symtab :: struct {
        sel_ref_cnt: u64;
        refs: *SEL;
        cls_def_cnt: u16;
        cat_def_cnt: u16;
        defs: [1] *void;
    }

}

Objective_C_Block_Basic :: struct {
    isa: *void;
    flags: s32;
    reserved: s32;
    invoke: (*void, args: ..Any) -> () #c_call;
    descriptor: *Objective_C_Block_Basic_Descriptor;

}

Objective_C_Block_Basic_Descriptor :: struct {
    reserved: u64;
    size: u64;

    copy_helper: (dst: *void, src: *void) #c_call;
    dispose_helper: (src: *void) #c_call;

    signature: *u8;
}

// Callback and opaque types

// Aliases and constants

#if CPU == .X64 {
    ARITH_SHIFT :: 32;
}

#if CPU == .ARM64 {
    ARITH_SHIFT :: 32;
}

#if CPU == .X64 {
    arith_t :: s64;
}

#if CPU == .ARM64 {
    arith_t :: s64;
}

#if CPU == .X64 {
    Cache :: *objc_cache;
}

#if CPU == .ARM64 {
    Cache :: *objc_cache;
}

CGFloat :: float64;

#if CPU == .X64 {
    CLS_CLASS :: 0x1;
}

#if CPU == .ARM64 {
    CLS_CLASS :: 0x1;
}

#if CPU == .X64 {
    CLS_CONSTRUCTING :: 0x10000;
}

#if CPU == .ARM64 {
    CLS_CONSTRUCTING :: 0x10000;
}

#if CPU == .X64 {
    CLS_EXT :: 0x20000;
}

#if CPU == .ARM64 {
    CLS_EXT :: 0x20000;
}

#if CPU == .X64 {
    CLS_FLUSH_CACHE :: 0x20;
}

#if CPU == .ARM64 {
    CLS_FLUSH_CACHE :: 0x20;
}

#if CPU == .X64 {
    CLS_FROM_BUNDLE :: 0x1000;
}

#if CPU == .ARM64 {
    CLS_FROM_BUNDLE :: 0x1000;
}

#if CPU == .X64 {
    CLS_GROW_CACHE :: 0x40;
}

#if CPU == .ARM64 {
    CLS_GROW_CACHE :: 0x40;
}

#if CPU == .X64 {
    CLS_HAS_CXX_STRUCTORS :: 0x2000;
}

#if CPU == .ARM64 {
    CLS_HAS_CXX_STRUCTORS :: 0x2000;
}

#if CPU == .X64 {
    CLS_HAS_LOAD_METHOD :: 0x8000;
}

#if CPU == .ARM64 {
    CLS_HAS_LOAD_METHOD :: 0x8000;
}

#if CPU == .X64 {
    CLS_INITIALIZED :: 0x4;
}

#if CPU == .ARM64 {
    CLS_INITIALIZED :: 0x4;
}

#if CPU == .X64 {
    CLS_INITIALIZING :: 0x800;
}

#if CPU == .ARM64 {
    CLS_INITIALIZING :: 0x800;
}

#if CPU == .X64 {
    CLS_JAVA_CLASS :: 0x400;
}

#if CPU == .ARM64 {
    CLS_JAVA_CLASS :: 0x400;
}

#if CPU == .X64 {
    CLS_JAVA_HYBRID :: 0x200;
}

#if CPU == .ARM64 {
    CLS_JAVA_HYBRID :: 0x200;
}

#if CPU == .X64 {
    CLS_MAPPED :: 0x10;
}

#if CPU == .ARM64 {
    CLS_MAPPED :: 0x10;
}

#if CPU == .X64 {
    CLS_META :: 0x2;
}

#if CPU == .ARM64 {
    CLS_META :: 0x2;
}

#if CPU == .X64 {
    CLS_METHOD_ARRAY :: 0x100;
}

#if CPU == .ARM64 {
    CLS_METHOD_ARRAY :: 0x100;
}

#if CPU == .X64 {
    CLS_NEED_BIND :: 0x80;
}

#if CPU == .ARM64 {
    CLS_NEED_BIND :: 0x80;
}

#if CPU == .X64 {
    CLS_NO_METHOD_ARRAY :: 0x4000;
}

#if CPU == .ARM64 {
    CLS_NO_METHOD_ARRAY :: 0x4000;
}

#if CPU == .X64 {
    CLS_POSING :: 0x8;
}

#if CPU == .ARM64 {
    CLS_POSING :: 0x8;
}

dispatch_data_t :: *NSObject;

dispatch_queue_t :: *NSObject;

#if CPU == .X64 {
    marg_list :: *void;
}

#if CPU == .ARM64 {
    marg_list :: *void;
}

#if CPU == .X64 {
    marg_prearg_size :: 0;
}

#if CPU == .ARM64 {
    marg_prearg_size :: 0;
}

#if CPU == .X64 {
    Module :: *objc_module;
}

#if CPU == .ARM64 {
    Module :: *objc_module;
}

NSColorSpaceName :: *NSString;

NSHPUXOperatingSystem :: 4;

NSInteger :: s64;

NSMACHOperatingSystem :: 5;

NSNotificationName :: *NSString;

NSOSF1OperatingSystem :: 7;

NSPasteboardType :: *NSString;

NSRunLoopMode :: *NSString;

NSSize :: CGSize;

NSSolarisOperatingSystem :: 3;

NSStringEncoding :: NSUInteger;

NSSunOSOperatingSystem :: 6;

NSTimeInterval :: float64;

NSUInteger :: u64;
NSErrorDomain :: *NSString;
NSErrorUserInfoKey :: *NSString;

NSUIntegerMax :: 0xFFFFFFFFFFFFFFFF;

NSUTF32LittleEndianStringEncoding :: 0x9c000100;

NSUTF32StringEncoding :: 0x8c000100;

NSUTF8StringEncoding :: 4;

NSWindows95OperatingSystem :: 2;

NSWindowsNTOperatingSystem :: 1;

#if CPU == .X64 {
    OBJC_NEXT_METHOD_LIST :: 1;
}

#if CPU == .ARM64 {
    OBJC_NEXT_METHOD_LIST :: 1;
}

#if CPU == .X64 {
    OBSOLETE_OBJC_GETCLASSES :: 1;
}

#if CPU == .ARM64 {
    OBSOLETE_OBJC_GETCLASSES :: 1;
}

Selector :: *void;

#if CPU == .X64 {
    STR :: *u8;
}

#if CPU == .ARM64 {
    STR :: *u8;
}

#if CPU == .X64 {
    Symtab :: *objc_symtab;
}

#if CPU == .ARM64 {
    Symtab :: *objc_symtab;
}

#if CPU == .X64 {
    uarith_t :: u64;
}

#if CPU == .ARM64 {
    uarith_t :: u64;
}

// Native storage

// Convenience operations

autorelease :: (self: *$instancetype) -> id #no_context {
    Send :: #type (receiver: *void, op: *void) -> id #c_call;
    send := cast(Send) binding_objc_send;
    return send(cast(*void) self, binding_objc_selector("autorelease"));
}

class :: (self: id) -> Class #no_context {
    return object_getClass(self);
}

class :: ($type: Type) -> Class #no_context {
    name := Native_Memory.terminated_copy(type_info(type).name);
    defer Native_Memory.release(name);
    return cast(Class) binding_objc_class(name);
}

init_objective_c :: () {
    if !binding_objc_class("NSObject") binding_abort();
}

init_objective_c_foundation :: () {
    if !binding_objc_class("NSString") binding_abort();
}

init_objective_c_selector_struct :: (selectors: *$T) {
    for member: type_info(T).members {
        if (member.flags & .CONSTANT) != 0 continue;
        if member.type != type_info(Selector) binding_abort();

        text := Native_Memory.terminated_copy(member.name);
        for i: 0..member.name.count - 1 if text[i] == #char "_" text[i] = #char ":";

        slot := cast(*Selector) (cast(*u8) selectors + member.offset_in_bytes);
        slot.* = binding_objc_selector(text);
        Native_Memory.release(text);
    }
}

isEqual :: (self: id, object: id) -> bool #no_context {
    Send :: #type (receiver: *void, op: *void, a0: type_of(object)) -> BOOL #c_call;
    send := cast(Send) binding_objc_send;
    return send(cast(*void) self, binding_objc_selector("isEqual:"), object) != NO;
}

NSMakePoint :: (x: CGFloat, y: CGFloat) -> NSPoint {
    return NSPoint.{ x, y };
}

NSMakeRect :: (x: CGFloat, y: CGFloat, w: CGFloat, h: CGFloat) -> NSRect {
    return NSRect.{ NSPoint.{ x, y }, NSSize.{ w, h } };
}

NSMakeSize :: (w: CGFloat, h: CGFloat) -> NSSize {
    return NSSize.{ w, h };
}

objc_alloc :: (class: Class) -> id #no_context {
    Send :: #type (receiver: *void, op: *void) -> id #c_call;
    send := cast(Send) binding_objc_send;
    return send(cast(*void) class, binding_objc_selector("alloc"));
}

objc_alloc :: ($type: Type) -> *type #no_context {
    Send :: #type (receiver: *void, op: *void) -> *type #c_call;
    binding_name := Native_Memory.terminated_copy(type_info(type).name);

    defer Native_Memory.release(binding_name);
    send := cast(Send) binding_objc_send;

    return send(cast(*void) binding_objc_class(binding_name), binding_objc_selector("alloc"));
}

objc_copy :: (self: *$instancetype) -> *instancetype #no_context {
    Send :: #type (receiver: *void, op: *void) -> *instancetype #c_call;
    send := cast(Send) binding_objc_send;
    return send(cast(*void) self, binding_objc_selector("copy"));
}

objc_finalize_class :: (my_class: Class) {
    objc_registerClassPair(my_class);
}

objc_init :: (self: *$type) -> *type #no_context {
    Send :: #type (receiver: *void, op: *void) -> *type #c_call;
    send := cast(Send) binding_objc_send;
    return send(cast(*void) self, binding_objc_selector("init"));
}

objc_msgSend_typed :: inline (target: *void, selector: Selector) -> *void #no_context {
    Send :: #type (target: *void, op: Selector) -> *void #c_call;
    send := cast(Send) binding_objc_send;
    return send(target, selector);
}

objc_new :: ($type: Type) -> *type #no_context {
    return objc_init(objc_alloc(type));
}

release :: (self: *$instancetype) -> id #no_context {
    Send :: #type (receiver: *void, op: *void) -> void #c_call;
    send := cast(Send) binding_objc_send;
    send(cast(*void) self, binding_objc_selector("release"));
    return null;
}

retain :: (self: *$instancetype) -> *instancetype #no_context {
    Send :: #type (receiver: *void, op: *void) -> *instancetype #c_call;
    send := cast(Send) binding_objc_send;
    return send(cast(*void) self, binding_objc_selector("retain"));
}

// The runtime's own entry points take a C string, which a wrapper here that takes a Jai string would hide.
objc_allocateClassPair :: (super: Class, name: *u8, extra_bytes: u64) -> Class #c_call {
    return Runtime.objc_allocateClassPair(super, name, extra_bytes);
}

objc_getClass :: (name: *u8) -> Class #c_call {
    return Runtime.objc_getClass(name);
}

objc_getProtocol :: (name: *u8) -> *Protocol #c_call {
    return Runtime.objc_getProtocol(name);
}

objc_lookUpClass :: (name: *u8) -> Class #c_call {
    return Runtime.objc_lookUpClass(name);
}

sel_getUid :: (name: *u8) -> SEL #c_call {
    return Runtime.sel_getUid(name);
}

sel_registerName :: (name: *u8) -> SEL #c_call {
    return Runtime.sel_registerName(name);
}

objc_allocateClassPair :: (super: Class, name: string, extra_bytes: u64 = 0) -> Class {
    binding_name := Native_Memory.terminated_copy(name);
    defer Native_Memory.release(binding_name);
    return objc_allocateClassPair(super, binding_name, extra_bytes);
}

objc_getClass :: (name: string) -> Class {
    binding_name := Native_Memory.terminated_copy(name);
    defer Native_Memory.release(binding_name);
    return objc_getClass(binding_name);
}

objc_getProtocol :: (name: string) -> *Protocol {
    binding_name := Native_Memory.terminated_copy(name);
    defer Native_Memory.release(binding_name);
    return objc_getProtocol(binding_name);
}

objc_lookUpClass :: (name: string) -> Class {
    binding_name := Native_Memory.terminated_copy(name);
    defer Native_Memory.release(binding_name);
    return objc_lookUpClass(binding_name);
}

sel_getUid :: (name: string) -> Selector {
    binding_name := Native_Memory.terminated_copy(name);
    defer Native_Memory.release(binding_name);
    return sel_getUid(binding_name);
}

sel_registerName :: (name: string) -> Selector {
    binding_name := Native_Memory.terminated_copy(name);
    defer Native_Memory.release(binding_name);
    return sel_registerName(binding_name);
}

selector :: (sel_str: string) -> Selector {
    return sel_registerName(sel_str);
}

superclass :: (self: id) -> Class #no_context {
    return class_getSuperclass(object_getClass(self));
}

to_string :: (str: *NSString) -> string {
    text := NSString.UTF8String(str);
    if !text return "";

    count: s64;
    while text[count] count += 1;

    return .{ data = text, count = count };
}
