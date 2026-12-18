// Native macOS WKWebView host for Tawks Hosted Activities (Lampfoot, Cards, Outroads,
// Longtable, Encore, and any community activity registered with a `client_url`).
//
// Embeds a real sandboxed `<iframe sandbox="allow-scripts allow-pointer-lock">` inside a
// WKWebView attached to the Forma NSWindow's contentView, implementing the exact
// `@tawks/activity-sdk/protocol` v1 MessageChannel bridge from `activity-frame.svelte`.

#import <AppKit/AppKit.h>
#import <CoreGraphics/CoreGraphics.h>
#import <Foundation/Foundation.h>
#import <WebKit/WebKit.h>

typedef void (*FormaWebViewMsgCallback)(const char *json_utf8);

static NSString *forma_escape_html_attr(NSString *s) {
    NSMutableString *m = [s mutableCopy];
    [m replaceOccurrencesOfString:@"&" withString:@"&amp;" options:0 range:NSMakeRange(0, m.length)];
    [m replaceOccurrencesOfString:@"\"" withString:@"&quot;" options:0 range:NSMakeRange(0, m.length)];
    [m replaceOccurrencesOfString:@"<" withString:@"&lt;" options:0 range:NSMakeRange(0, m.length)];
    [m replaceOccurrencesOfString:@">" withString:@"&gt;" options:0 range:NSMakeRange(0, m.length)];
    return m;
}

static NSString *forma_json_string_literal(NSString *s) {
    if (!s) return @"\"\"";
    NSData *data = [NSJSONSerialization dataWithJSONObject:@[s] options:0 error:nil];
    if (!data) return @"\"\"";
    NSString *arr = [[NSString alloc] initWithData:data encoding:NSUTF8StringEncoding];
    if (arr.length < 2) return @"\"\"";
    return [arr substringWithRange:NSMakeRange(1, arr.length - 2)];
}

static NSString *forma_base_shim_js(BOOL routeDomFullscreen) {
    NSString *fsShim = routeDomFullscreen
        ? @"  try {\n"
           "    let _fsEl = null;\n"
           "    function _emitFs(el) {\n"
           "      try { document.dispatchEvent(new Event('fullscreenchange')); } catch (e) {}\n"
           "      try { document.dispatchEvent(new Event('webkitfullscreenchange')); } catch (e) {}\n"
           "      if (el) {\n"
           "        try { el.dispatchEvent(new Event('fullscreenchange')); } catch (e) {}\n"
           "        try { el.dispatchEvent(new Event('webkitfullscreenchange')); } catch (e) {}\n"
           "      }\n"
           "    }\n"
           "    function _notifyFs(on) {\n"
           "      try {\n"
           "        window.webkit && window.webkit.messageHandlers && window.webkit.messageHandlers.tawksActivity &&\n"
           "          window.webkit.messageHandlers.tawksActivity.postMessage(JSON.stringify({ type: 'fullscreen', on: !!on }));\n"
           "      } catch (e) {}\n"
           "    }\n"
           "    const _reqFs = function() {\n"
           "      _fsEl = this || document.documentElement;\n"
           "      _notifyFs(true);\n"
           "      _emitFs(_fsEl);\n"
           "      return Promise.resolve();\n"
           "    };\n"
           "    const _exitFs = function() {\n"
           "      const prev = _fsEl;\n"
           "      _fsEl = null;\n"
           "      _notifyFs(false);\n"
           "      _emitFs(prev);\n"
           "      return Promise.resolve();\n"
           "    };\n"
           "    Object.defineProperty(Element.prototype, 'requestFullscreen', { configurable: true, value: _reqFs });\n"
           "    Object.defineProperty(Element.prototype, 'webkitRequestFullscreen', { configurable: true, value: _reqFs });\n"
           "    Object.defineProperty(Document.prototype, 'exitFullscreen', { configurable: true, value: _exitFs });\n"
           "    Object.defineProperty(Document.prototype, 'webkitExitFullscreen', { configurable: true, value: _exitFs });\n"
           "    Object.defineProperty(Document.prototype, 'fullscreenElement', { configurable: true, get: function() { return _fsEl; } });\n"
           "    Object.defineProperty(Document.prototype, 'webkitFullscreenElement', { configurable: true, get: function() { return _fsEl; } });\n"
           "    Object.defineProperty(Document.prototype, 'fullscreenEnabled', { configurable: true, get: function() { return true; } });\n"
           "    Object.defineProperty(Document.prototype, 'webkitFullscreenEnabled', { configurable: true, get: function() { return true; } });\n"
           "    window.addEventListener('keydown', function(e) {\n"
           "      if (e.key === 'Escape' && _fsEl) {\n"
           "        e.preventDefault();\n"
           "        _exitFs();\n"
           "      }\n"
           "    }, true);\n"
           "  } catch (e) {}\n"
        : @"";
    return [NSString stringWithFormat:
        @"(function(){\n"
         "  try {\n"
         "    var _nativePads = [];\n"
         "    var _nativePadIds = {};\n"
         "    function _makePad(p, idx) {\n"
         "      var btns = (p.buttons || []).map(function(v) {\n"
         "        return { pressed: v > 0.5, touched: v > 0.05, value: v };\n"
         "      });\n"
         "      return {\n"
         "        id: p.id || 'Xbox 360 Wireless Controller',\n"
         "        index: idx,\n"
         "        connected: true,\n"
         "        mapping: 'standard',\n"
         "        axes: (p.axes || [0, 0, 0, 0]).slice(),\n"
         "        buttons: btns,\n"
         "        timestamp: performance.now(),\n"
         "        hapticActuators: [],\n"
         "        vibrationActuator: null\n"
         "      };\n"
         "    }\n"
         "    function _applyNativePads(rawList) {\n"
         "      var list = Array.isArray(rawList) ? rawList : [];\n"
         "      var nextIds = {};\n"
         "      var nextPads = [];\n"
         "      for (var i = 0; i < list.length; i++) {\n"
         "        var pad = _makePad(list[i], i);\n"
         "        nextIds[pad.id] = pad;\n"
         "        nextPads.push(pad);\n"
         "        if (!_nativePadIds[pad.id]) {\n"
         "          try {\n"
         "            var ce = new Event('gamepadconnected');\n"
         "            Object.defineProperty(ce, 'gamepad', { value: pad });\n"
         "            window.dispatchEvent(ce);\n"
         "          } catch (e) {}\n"
         "        }\n"
         "      }\n"
         "      for (var oldId in _nativePadIds) {\n"
         "        if (!nextIds[oldId]) {\n"
         "          try {\n"
         "            var de = new Event('gamepaddisconnected');\n"
         "            var oldPad = _nativePadIds[oldId];\n"
         "            Object.defineProperty(de, 'gamepad', { value: Object.assign({}, oldPad, { connected: false }) });\n"
         "            window.dispatchEvent(de);\n"
         "          } catch (e) {}\n"
         "        }\n"
         "      }\n"
         "      _nativePadIds = nextIds;\n"
         "      _nativePads = nextPads;\n"
         "    }\n"
         "    window.__tawksPushGamepads = function(jsonStr) {\n"
         "      var parsed = [];\n"
         "      try { parsed = typeof jsonStr === 'string' ? JSON.parse(jsonStr) : (jsonStr || []); } catch (e) { parsed = []; }\n"
         "      _applyNativePads(parsed);\n"
         "      try {\n"
         "        var frames = document.querySelectorAll('iframe');\n"
         "        for (var i = 0; i < frames.length; i++) {\n"
         "          if (frames[i] && frames[i].contentWindow) {\n"
         "            frames[i].contentWindow.postMessage({ __tawksPads: parsed }, '*');\n"
         "          }\n"
         "        }\n"
         "      } catch (e) {}\n"
         "    };\n"
         "    window.addEventListener('message', function(e) {\n"
         "      var d = e && e.data;\n"
         "      if (d && typeof d === 'object' && Array.isArray(d.__tawksPads)) {\n"
         "        _applyNativePads(d.__tawksPads);\n"
         "      }\n"
         "    });\n"
         "    if (navigator && typeof navigator.getGamepads === 'function') {\n"
         "      const orig = navigator.getGamepads.bind(navigator);\n"
         "      Object.defineProperty(navigator, 'getGamepads', {\n"
         "        configurable: true,\n"
         "        value: function() {\n"
         "          var base = [];\n"
         "          try { base = Array.from(orig() || []).filter(function(p) { return !!p; }); } catch (e) { base = []; }\n"
         "          if (!_nativePads.length) return base;\n"
         "          var out = base.slice();\n"
         "          for (var i = 0; i < _nativePads.length; i++) {\n"
         "            var p = _nativePads[i];\n"
         "            out.push(Object.assign({}, p, { index: out.length }));\n"
         "          }\n"
         "          return out;\n"
         "        }\n"
         "      });\n"
         "    }\n"
         "  } catch (e) {}\n"
         "  try {\n"
         "    let _plEl = null;\n"
         "    function _emitPl() {\n"
         "      try { document.dispatchEvent(new Event('pointerlockchange')); } catch (e) {}\n"
         "      try { document.dispatchEvent(new Event('webkitpointerlockchange')); } catch (e) {}\n"
         "    }\n"
         "    function _notifyPl(on) {\n"
         "      try {\n"
         "        window.webkit && window.webkit.messageHandlers && window.webkit.messageHandlers.tawksPointerLock &&\n"
         "          window.webkit.messageHandlers.tawksPointerLock.postMessage(on ? 'lock' : 'unlock');\n"
         "      } catch (e) {}\n"
         "    }\n"
         "    const _reqPl = function() {\n"
         "      if (_plEl === this) return Promise.resolve();\n"
         "      _plEl = this || document.documentElement;\n"
         "      _notifyPl(true);\n"
         "      _emitPl();\n"
         "      return Promise.resolve();\n"
         "    };\n"
         "    const _exitPl = function() {\n"
         "      if (!_plEl) return;\n"
         "      _plEl = null;\n"
         "      _notifyPl(false);\n"
         "      _emitPl();\n"
         "    };\n"
         "    Object.defineProperty(Element.prototype, 'requestPointerLock', { configurable: true, value: _reqPl });\n"
         "    Object.defineProperty(Element.prototype, 'webkitRequestPointerLock', { configurable: true, value: _reqPl });\n"
         "    Object.defineProperty(Document.prototype, 'exitPointerLock', { configurable: true, value: _exitPl });\n"
         "    Object.defineProperty(Document.prototype, 'webkitExitPointerLock', { configurable: true, value: _exitPl });\n"
         "    Object.defineProperty(Document.prototype, 'pointerLockElement', { configurable: true, get: function() { return _plEl; } });\n"
         "    Object.defineProperty(Document.prototype, 'webkitPointerLockElement', { configurable: true, get: function() { return _plEl; } });\n"
         "    function _dispatchPlMove(dx, dy) {\n"
         "      if (!_plEl) return;\n"
         "      try {\n"
         "        const ev = new MouseEvent('mousemove', { bubbles: true, cancelable: true, view: window });\n"
         "        Object.defineProperty(ev, 'movementX', { value: dx });\n"
         "        Object.defineProperty(ev, 'movementY', { value: dy });\n"
         "        _plEl.dispatchEvent(ev);\n"
         "      } catch (e) {}\n"
         "    }\n"
         "    window.__tawksPointerMove = function(dx, dy) {\n"
         "      _dispatchPlMove(dx, dy);\n"
         "      try {\n"
         "        var f = document.getElementById('act');\n"
         "        if (f && f.contentWindow) f.contentWindow.postMessage({ __tawksPL: 'move', dx: dx, dy: dy }, '*');\n"
         "      } catch (e) {}\n"
         "    };\n"
         "    window.__tawksPointerUnlock = function() {\n"
         "      if (_plEl) { _plEl = null; _emitPl(); }\n"
         "      try {\n"
         "        var f = document.getElementById('act');\n"
         "        if (f && f.contentWindow) f.contentWindow.postMessage({ __tawksPL: 'unlock' }, '*');\n"
         "      } catch (e) {}\n"
         "    };\n"
         "    window.addEventListener('message', function(e) {\n"
         "      var d = e && e.data;\n"
         "      if (!d || typeof d !== 'object') return;\n"
         "      if (d.__tawksPL === 'move') _dispatchPlMove(d.dx || 0, d.dy || 0);\n"
         "      else if (d.__tawksPL === 'unlock' && _plEl) { _plEl = null; _emitPl(); }\n"
         "    });\n"
         "  } catch (e) {}\n"
         "%@"
         "  function log(kind, msg) {\n"
         "    try {\n"
         "      window.webkit && window.webkit.messageHandlers && window.webkit.messageHandlers.tawksActivityLog &&\n"
         "        window.webkit.messageHandlers.tawksActivityLog.postMessage(kind + ': ' + msg);\n"
         "    } catch (e) {}\n"
         "  }\n"
         "  window.addEventListener('error', function(e) {\n"
         "    log('error', (e && e.message) + ' @ ' + (e && e.filename) + ':' + (e && e.lineno));\n"
         "  });\n"
         "  window.addEventListener('unhandledrejection', function(e) {\n"
         "    var r = e && e.reason;\n"
         "    log('rejection', (r && r.stack) ? String(r.stack) : String(r));\n"
         "  });\n"
         "})();",
        fsShim];
}

@interface FormaActivityHost : NSObject <WKScriptMessageHandler, WKNavigationDelegate>
@property (nonatomic, strong) WKWebView *webView;
@property (nonatomic, copy) NSString *sessionKey;
@property (nonatomic, assign) FormaWebViewMsgCallback callback;
@property (nonatomic, assign) NSRect lastFrame;
@property (nonatomic, assign) BOOL lastVisible;
@property (nonatomic, assign) BOOL hasAppliedFrame;
@property (nonatomic, assign) BOOL pointerLocked;
@property (nonatomic, strong) id pointerEventMonitor;
@property (nonatomic, strong) id windowResignObserver;
@end

@implementation FormaActivityHost

+ (instancetype)shared {
    static FormaActivityHost *inst = nil;
    static dispatch_once_t onceToken;
    dispatch_once(&onceToken, ^{
        inst = [[FormaActivityHost alloc] init];
    });
    return inst;
}

- (NSWindow *)targetWindow {
    NSApplication *app = [NSApplication sharedApplication];
    if (app.mainWindow && app.mainWindow.contentView) return app.mainWindow;
    if (app.keyWindow && app.keyWindow.contentView) return app.keyWindow;
    for (NSWindow *w in app.windows) {
        if (w.isVisible && w.contentView) return w;
    }
    for (NSWindow *w in app.windows) {
        if (w.contentView) return w;
    }
    return app.windows.firstObject;
}

- (void)webView:(WKWebView *)webView didFinishNavigation:(WKNavigation *)navigation {
    (void)webView; (void)navigation;
    fprintf(stderr, "[activity-webview/nav] didFinishNavigation session=%s\n",
            self.sessionKey ? self.sessionKey.UTF8String : "");
    fflush(stderr);
}

- (void)webView:(WKWebView *)webView
didFailProvisionalNavigation:(WKNavigation *)navigation
      withError:(NSError *)error {
    (void)webView; (void)navigation;
    fprintf(stderr, "[activity-webview/nav] didFailProvisionalNavigation session=%s err=%s\n",
            self.sessionKey ? self.sessionKey.UTF8String : "",
            error.localizedDescription.UTF8String ?: "");
    fflush(stderr);
}

- (void)webView:(WKWebView *)webView
didFailNavigation:(WKNavigation *)navigation
      withError:(NSError *)error {
    (void)webView; (void)navigation;
    fprintf(stderr, "[activity-webview/nav] didFailNavigation session=%s err=%s\n",
            self.sessionKey ? self.sessionKey.UTF8String : "",
            error.localizedDescription.UTF8String ?: "");
    fflush(stderr);
}

- (void)webViewWebContentProcessDidTerminate:(WKWebView *)webView {
    (void)webView;
    fprintf(stderr, "[activity-webview/nav] webContentProcessDidTerminate session=%s\n",
            self.sessionKey ? self.sessionKey.UTF8String : "");
    fflush(stderr);
    [self close];
}

- (void)setPointerLockedNative:(BOOL)lock notifyJS:(BOOL)notifyJS {
    if (lock == self.pointerLocked) return;
    if (lock) {
        if (!self.webView || self.webView.hidden) return;
        self.pointerLocked = YES;
        CGAssociateMouseAndMouseCursorPosition(false);
        [NSCursor hide];
        __weak FormaActivityHost *weakSelf = self;
        NSEventMask mask = NSEventMaskMouseMoved | NSEventMaskLeftMouseDragged |
                           NSEventMaskRightMouseDragged | NSEventMaskOtherMouseDragged |
                           NSEventMaskKeyDown;
        self.pointerEventMonitor = [NSEvent addLocalMonitorForEventsMatchingMask:mask handler:^NSEvent *(NSEvent *event) {
            FormaActivityHost *strongSelf = weakSelf;
            if (!strongSelf || !strongSelf.pointerLocked) return event;
            if (event.type == NSEventTypeKeyDown) {
                if (event.keyCode == 53) { // Escape
                    [strongSelf setPointerLockedNative:NO notifyJS:YES];
                    return nil;
                }
                return event;
            }
            CGFloat dx = event.deltaX;
            CGFloat dy = event.deltaY;
            if ((dx != 0.0 || dy != 0.0) && strongSelf.webView) {
                NSString *js = [NSString stringWithFormat:@"window.__tawksPointerMove && window.__tawksPointerMove(%.3f, %.3f);", dx, dy];
                [strongSelf.webView evaluateJavaScript:js completionHandler:nil];
            }
            return event;
        }];
        self.windowResignObserver = [[NSNotificationCenter defaultCenter]
            addObserverForName:NSWindowDidResignKeyNotification
                        object:nil
                         queue:[NSOperationQueue mainQueue]
                    usingBlock:^(NSNotification *note) {
                        (void)note;
                        [weakSelf setPointerLockedNative:NO notifyJS:YES];
                    }];
    } else {
        self.pointerLocked = NO;
        if (self.pointerEventMonitor) {
            [NSEvent removeMonitor:self.pointerEventMonitor];
            self.pointerEventMonitor = nil;
        }
        if (self.windowResignObserver) {
            [[NSNotificationCenter defaultCenter] removeObserver:self.windowResignObserver];
            self.windowResignObserver = nil;
        }
        CGAssociateMouseAndMouseCursorPosition(true);
        [NSCursor unhide];
        if (notifyJS && self.webView) {
            [self.webView evaluateJavaScript:@"window.__tawksPointerUnlock && window.__tawksPointerUnlock();" completionHandler:nil];
        }
    }
}

- (void)userContentController:(WKUserContentController *)userContentController
      didReceiveScriptMessage:(WKScriptMessage *)message {
    (void)userContentController;
    if ([message.name isEqualToString:@"tawksPointerLock"]) {
        NSString *cmd = [message.body isKindOfClass:[NSString class]] ? (NSString *)message.body : @"";
        [self setPointerLockedNative:[cmd isEqualToString:@"lock"] notifyJS:NO];
        return;
    }
    if ([message.name isEqualToString:@"tawksActivityLog"]) {
        NSString *txt = [message.body isKindOfClass:[NSString class]]
            ? (NSString *)message.body
            : [NSString stringWithFormat:@"%@", message.body];
        fprintf(stderr, "[activity-webview/js] %s\n", txt.UTF8String ?: "");
        fflush(stderr);
        return;
    }
    if (!self.callback) return;
    NSString *payload = nil;
    if ([message.body isKindOfClass:[NSString class]]) {
        payload = (NSString *)message.body;
    } else if ([NSJSONSerialization isValidJSONObject:message.body]) {
        NSData *d = [NSJSONSerialization dataWithJSONObject:message.body options:0 error:nil];
        if (d) payload = [[NSString alloc] initWithData:d encoding:NSUTF8StringEncoding];
    }
    if (payload.length > 0) {
        self.callback(payload.UTF8String);
    }
}

- (NSString *)buildWrapperHTMLWithURL:(NSString *)clientUrl
                             initJSON:(NSString *)initJson
                        defaultAction:(NSString *)defaultAction {
    NSString *safeUrl = forma_escape_html_attr(clientUrl ?: @"about:blank");
    NSString *initLit = forma_json_string_literal(initJson ?: @"{}");
    NSString *actLit = forma_json_string_literal(defaultAction ?: @"input");
    return [NSString stringWithFormat:
@"<!doctype html>\n"
"<html><head><meta charset=\"utf-8\"><style>\n"
"html,body{margin:0;padding:0;width:100%%;height:100%%;overflow:hidden;background:#000;}\n"
"iframe{position:fixed;inset:0;width:100%%;height:100%%;border:0;background:#000;}\n"
"</style></head><body>\n"
"<iframe id=\"act\" src=\"%@\" sandbox=\"allow-scripts allow-pointer-lock\" "
"allow=\"fullscreen; gamepad; autoplay\" allowfullscreen referrerpolicy=\"no-referrer\"></iframe>\n"
"<script>\n"
"(function(){\n"
"  const PROTOCOL = 'tawks.activity';\n"
"  const VERSION = 1;\n"
"  const DEFAULT_ACTION = %@;\n"
"  const frame = document.getElementById('act');\n"
"  let initData = {};\n"
"  try { initData = JSON.parse(%@); } catch(e) { initData = {}; }\n"
"  let latestState = (initData && 'state' in initData) ? initData.state : null;\n"
"  let latestSound = (initData && initData.sound) ? initData.sound : { volume: 1, muted: false, hidden: false };\n"
"  let latestSettings = (initData && initData.settings) ? initData.settings : {};\n"
"  let latestPtt = (initData && 'ptt_binding' in initData) ? initData.ptt_binding : null;\n"
"  let port = null;\n"
"  function postHost(msg){ if (port) { try { port.postMessage(msg); } catch(e){} } }\n"
"  function sendNative(obj){\n"
"    try { window.webkit.messageHandlers.tawksActivity.postMessage(JSON.stringify(obj)); } catch(e){}\n"
"  }\n"
"  function onGameMessage(event){\n"
"    const msg = event.data;\n"
"    if (!msg || typeof msg !== 'object') return;\n"
"    if (msg.type === 'send') {\n"
"      sendNative({ type: 'send', id: msg.id, action: DEFAULT_ACTION, input: msg.input });\n"
"    } else if (msg.type === 'call') {\n"
"      sendNative({ type: 'call', id: msg.id, action: msg.action, inputs: msg.inputs });\n"
"    } else if (msg.type === 'setting') {\n"
"      if (typeof msg.key === 'string') {\n"
"        if (msg.value === null || msg.value === undefined) delete latestSettings[msg.key];\n"
"        else latestSettings[msg.key] = msg.value;\n"
"        sendNative({ type: 'setting', key: msg.key, value: msg.value });\n"
"      }\n"
"    } else if (msg.type === 'push_to_talk') {\n"
"      sendNative({ type: 'push_to_talk', down: msg.down === true });\n"
"    } else if (msg.type === 'fullscreen') {\n"
"      sendNative({ type: 'fullscreen', on: msg.on === true });\n"
"      postHost({ type: 'fullscreen', on: msg.on === true });\n"
"    } else if (msg.type === 'microphone') {\n"
"      sendNative({ type: 'microphone', on: msg.on === true });\n"
"    } else if (msg.type === 'singing') {\n"
"      sendNative({ type: 'singing', on: msg.on === true });\n"
"    } else if (msg.type === 'presence') {\n"
"      sendNative({ type: 'presence', presence: msg.presence });\n"
"    }\n"
"  }\n"
"  window.addEventListener('message', function(event){\n"
"    if (!frame || !frame.contentWindow || event.source !== frame.contentWindow) return;\n"
"    const d = event.data;\n"
"    if (!d || typeof d !== 'object' || d.protocol !== PROTOCOL || d.type !== 'hello') return;\n"
"    if (port) { try { port.close(); } catch(e){} }\n"
"    const ch = new MessageChannel();\n"
"    port = ch.port1;\n"
"    port.onmessage = onGameMessage;\n"
"    frame.contentWindow.postMessage({ protocol: PROTOCOL, version: VERSION, type: 'welcome' }, '*', [ch.port2]);\n"
"    postHost({\n"
"      type: 'init',\n"
"      me: initData.me || { id: '' },\n"
"      lobby: initData.lobby || null,\n"
"      state: latestState,\n"
"      settings: latestSettings,\n"
"      sound: latestSound\n"
"    });\n"
"    postHost({ type: 'push_to_talk', binding: latestPtt });\n"
"  });\n"
"  window.__tawksPushState = function(jsonStr){\n"
"    try { latestState = JSON.parse(jsonStr); } catch(e) { return; }\n"
"    postHost({ type: 'state', state: latestState });\n"
"  };\n"
"  window.__tawksPushResult = function(id, ok, errMsg){\n"
"    if (ok) postHost({ type: 'result', id: id, ok: true });\n"
"    else postHost({ type: 'result', id: id, ok: false, error: errMsg || 'The move was not delivered.' });\n"
"  };\n"
"  window.__tawksPushSound = function(vol, muted, hidden){\n"
"    const next = {\n"
"      volume: typeof vol === 'number' ? Math.max(0, Math.min(1, vol)) : latestSound.volume,\n"
"      muted: typeof muted === 'boolean' ? muted : latestSound.muted,\n"
"      hidden: typeof hidden === 'boolean' ? hidden : latestSound.hidden\n"
"    };\n"
"    if (next.volume === latestSound.volume && next.muted === latestSound.muted && next.hidden === latestSound.hidden) return;\n"
"    latestSound = next;\n"
"    postHost({ type: 'sound', sound: latestSound });\n"
"  };\n"
"  window.__tawksPushMicrophone = function(state){\n"
"    postHost({ type: 'microphone', state: state || 'off' });\n"
"  };\n"
"  window.__tawksPushPitch = function(jsonStr){\n"
"    try {\n"
"      const samples = JSON.parse(jsonStr);\n"
"      if (Array.isArray(samples) && samples.length) postHost({ type: 'pitch', samples: samples });\n"
"    } catch(e) {}\n"
"  };\n"
"})();\n"
"</script></body></html>",
    safeUrl, actLit, initLit];
}

- (void)openSession:(NSString *)sessionKey
          clientURL:(NSString *)clientUrl
           initJSON:(NSString *)initJson
      defaultAction:(NSString *)defaultAction
           callback:(FormaWebViewMsgCallback)cb {
    self.callback = cb;
    if (self.webView && self.sessionKey && [self.sessionKey isEqualToString:sessionKey]) {
        return;
    }
    [self close];

    NSWindow *win = [self targetWindow];
    if (!win || !win.contentView) {
        return;
    }

    WKWebViewConfiguration *cfg = [[WKWebViewConfiguration alloc] init];
    cfg.mediaTypesRequiringUserActionForPlayback = WKAudiovisualMediaTypeNone;
    cfg.preferences.javaScriptCanOpenWindowsAutomatically = NO;
    if ([cfg.preferences respondsToSelector:@selector(setElementFullscreenEnabled:)]) {
        [cfg.preferences setValue:@NO forKey:@"elementFullscreenEnabled"];
    }
    WKUserContentController *ucc = [[WKUserContentController alloc] init];
    [ucc addScriptMessageHandler:self name:@"tawksActivity"];
    [ucc addScriptMessageHandler:self name:@"tawksActivityLog"];
    [ucc addScriptMessageHandler:self name:@"tawksPointerLock"];
    // Guard sandboxed cross-origin iframe APIs (e.g. WebKit Permissions-Policy throwing
    // SecurityError on navigator.getGamepads() inside a sandboxed iframe, which kills
    // requestAnimationFrame game loops like Lampfoot!) and forward JS errors to stderr.
    WKUserScript *shim = [[WKUserScript alloc] initWithSource:forma_base_shim_js(NO)
                                                injectionTime:WKUserScriptInjectionTimeAtDocumentStart
                                             forMainFrameOnly:NO];
    [ucc addUserScript:shim];
    cfg.userContentController = ucc;

    WKWebView *wv = [[WKWebView alloc] initWithFrame:NSMakeRect(0, 0, 960, 640) configuration:cfg];
    wv.wantsLayer = YES;
    wv.navigationDelegate = self;
    wv.hidden = YES;

    [win.contentView addSubview:wv positioned:NSWindowAbove relativeTo:nil];
    self.webView = wv;
    self.sessionKey = sessionKey;
    self.hasAppliedFrame = NO;
    self.lastVisible = NO;
    self.lastFrame = NSZeroRect;

    NSString *html = [self buildWrapperHTMLWithURL:clientUrl initJSON:initJson defaultAction:defaultAction];
    [wv loadHTMLString:html baseURL:[NSURL URLWithString:@"https://tawks.app/"]];
}

- (void)openDirectSession:(NSString *)sessionKey
                  pageURL:(NSString *)pageUrl
                 callback:(FormaWebViewMsgCallback)cb {
    self.callback = cb;
    if (self.webView && self.sessionKey && [self.sessionKey isEqualToString:sessionKey]) {
        return;
    }
    [self close];

    NSWindow *win = [self targetWindow];
    if (!win || !win.contentView) {
        return;
    }

    WKWebViewConfiguration *cfg = [[WKWebViewConfiguration alloc] init];
    cfg.mediaTypesRequiringUserActionForPlayback = WKAudiovisualMediaTypeNone;
    cfg.preferences.javaScriptCanOpenWindowsAutomatically = NO;
    if ([cfg.preferences respondsToSelector:@selector(setElementFullscreenEnabled:)]) {
        [cfg.preferences setValue:@NO forKey:@"elementFullscreenEnabled"];
    }
    WKUserContentController *ucc = [[WKUserContentController alloc] init];
    [ucc addScriptMessageHandler:self name:@"tawksActivity"];
    [ucc addScriptMessageHandler:self name:@"tawksActivityLog"];
    [ucc addScriptMessageHandler:self name:@"tawksPointerLock"];
    WKUserScript *shim = [[WKUserScript alloc] initWithSource:forma_base_shim_js(YES)
                                                injectionTime:WKUserScriptInjectionTimeAtDocumentStart
                                             forMainFrameOnly:NO];
    [ucc addUserScript:shim];
    cfg.userContentController = ucc;

    WKWebView *wv = [[WKWebView alloc] initWithFrame:NSMakeRect(0, 0, 960, 640) configuration:cfg];
    wv.navigationDelegate = self;
    wv.hidden = YES;

    [win.contentView addSubview:wv positioned:NSWindowAbove relativeTo:nil];
    self.webView = wv;
    self.sessionKey = sessionKey;
    self.hasAppliedFrame = NO;
    self.lastVisible = NO;
    self.lastFrame = NSZeroRect;

    NSURL *u = [NSURL URLWithString:pageUrl ?: @"about:blank"];
    if (u) {
        [wv loadRequest:[NSURLRequest requestWithURL:u]];
    }
}

- (void)openPopoutSession:(NSString *)sessionKey
                  pageURL:(NSString *)pageUrl
                 initJSON:(NSString *)initJson
                 callback:(FormaWebViewMsgCallback)cb {
    self.callback = cb;
    if (self.webView && self.sessionKey && [self.sessionKey isEqualToString:sessionKey]) {
        return;
    }
    [self close];

    NSWindow *win = [self targetWindow];
    if (!win || !win.contentView) {
        return;
    }

    WKWebViewConfiguration *cfg = [[WKWebViewConfiguration alloc] init];
    cfg.mediaTypesRequiringUserActionForPlayback = WKAudiovisualMediaTypeNone;
    cfg.preferences.javaScriptCanOpenWindowsAutomatically = NO;
    if ([cfg.preferences respondsToSelector:@selector(setElementFullscreenEnabled:)]) {
        [cfg.preferences setValue:@NO forKey:@"elementFullscreenEnabled"];
    }
    WKUserContentController *ucc = [[WKUserContentController alloc] init];
    [ucc addScriptMessageHandler:self name:@"tawksActivity"];
    [ucc addScriptMessageHandler:self name:@"tawksActivityLog"];
    [ucc addScriptMessageHandler:self name:@"tawksPointerLock"];
    NSString *initLit = forma_json_string_literal(initJson ?: @"{}");
    NSString *initSrc = [NSString stringWithFormat:
        @"window.__TAWKS_POPOUT_NATIVE__ = true;\n"
         "try { window.__TAWKS_POPOUT_INIT__ = JSON.parse(%@); } catch (e) {}\n",
        initLit];
    WKUserScript *initScript = [[WKUserScript alloc] initWithSource:initSrc
                                                      injectionTime:WKUserScriptInjectionTimeAtDocumentStart
                                                   forMainFrameOnly:YES];
    WKUserScript *shim = [[WKUserScript alloc] initWithSource:forma_base_shim_js(YES)
                                                injectionTime:WKUserScriptInjectionTimeAtDocumentStart
                                             forMainFrameOnly:NO];
    [ucc addUserScript:initScript];
    [ucc addUserScript:shim];
    cfg.userContentController = ucc;

    WKWebView *wv = [[WKWebView alloc] initWithFrame:NSMakeRect(0, 0, 960, 640) configuration:cfg];
    wv.navigationDelegate = self;
    wv.hidden = YES;

    [win.contentView addSubview:wv positioned:NSWindowAbove relativeTo:nil];
    self.webView = wv;
    self.sessionKey = sessionKey;
    self.hasAppliedFrame = NO;
    self.lastVisible = NO;
    self.lastFrame = NSZeroRect;

    NSURL *u = [NSURL URLWithString:pageUrl ?: @"about:blank"];
    if (u) {
        [wv loadRequest:[NSURLRequest requestWithURL:u]];
    }
}

- (void)setLogicalFrame:(NSRect)logicalRect visible:(BOOL)visible {
    WKWebView *wv = self.webView;
    if (!wv) return;
    NSView *parent = wv.superview;
    if (!parent) {
        NSWindow *win = [self targetWindow];
        if (win && win.contentView) {
            [win.contentView addSubview:wv positioned:NSWindowAbove relativeTo:nil];
            parent = win.contentView;
        } else {
            return;
        }
    }
    CGFloat parentH = parent.bounds.size.height;
    CGFloat y = parent.isFlipped
        ? logicalRect.origin.y
        : (parentH - logicalRect.origin.y - logicalRect.size.height);
    NSRect nativeRect = NSMakeRect(
        round(logicalRect.origin.x),
        round(y),
        round(logicalRect.size.width),
        round(logicalRect.size.height)
    );
    if (!self.hasAppliedFrame || !NSEqualRects(nativeRect, self.lastFrame)) {
        wv.frame = nativeRect;
        self.lastFrame = nativeRect;
    }
    if (visible && wv.superview) {
        // Keep WKWebView above the Metal surface view
        [wv.superview addSubview:wv positioned:NSWindowAbove relativeTo:nil];
    }
    if (!self.hasAppliedFrame || visible != self.lastVisible) {
        wv.hidden = !visible;
        self.lastVisible = visible;
        if (!visible) {
            [self setPointerLockedNative:NO notifyJS:YES];
        }
        NSString *js = [NSString stringWithFormat:@"window.__tawksPushSound && window.__tawksPushSound(undefined, undefined, %@);", visible ? @"false" : @"true"];
        [wv evaluateJavaScript:js completionHandler:nil];
    }
    self.hasAppliedFrame = YES;
}

- (void)pushStateJSON:(NSString *)stateJson {
    WKWebView *wv = self.webView;
    if (!wv || !stateJson) return;
    NSString *lit = forma_json_string_literal(stateJson);
    NSString *js = [NSString stringWithFormat:
        @"if (window.__tawksPushState) window.__tawksPushState(%@);"
         "if (window.__tawksPopoutState) window.__tawksPopoutState(%@);",
        lit, lit];
    [wv evaluateJavaScript:js completionHandler:nil];
}

- (void)pushResultId:(int64_t)reqId ok:(BOOL)ok error:(NSString *)errMsg {
    WKWebView *wv = self.webView;
    if (!wv) return;
    NSString *errLit = forma_json_string_literal(errMsg ?: @"");
    NSString *okStr = ok ? @"true" : @"false";
    NSString *js = [NSString stringWithFormat:
        @"if (window.__tawksPushResult) window.__tawksPushResult(%lld, %@, %@);"
         "if (window.__tawksPopoutResult) window.__tawksPopoutResult(%lld, %@, %@);",
        (long long)reqId, okStr, errLit,
        (long long)reqId, okStr, errLit];
    [wv evaluateJavaScript:js completionHandler:nil];
}

- (void)pushSoundVolume:(float)vol muted:(BOOL)muted {
    WKWebView *wv = self.webView;
    if (!wv) return;
    NSString *js = [NSString stringWithFormat:@"window.__tawksPushSound && window.__tawksPushSound(%.3f, %@, undefined);",
                    vol, muted ? @"true" : @"false"];
    [wv evaluateJavaScript:js completionHandler:nil];
}

- (void)pushMicrophoneState:(NSString *)state {
    WKWebView *wv = self.webView;
    if (!wv) return;
    NSString *lit = forma_json_string_literal(state ?: @"off");
    NSString *js = [NSString stringWithFormat:@"window.__tawksPushMicrophone && window.__tawksPushMicrophone(%@);", lit];
    [wv evaluateJavaScript:js completionHandler:nil];
}

- (void)pushPitchJSON:(NSString *)samplesJson {
    WKWebView *wv = self.webView;
    if (!wv) return;
    NSString *lit = forma_json_string_literal(samplesJson ?: @"[]");
    NSString *js = [NSString stringWithFormat:@"window.__tawksPushPitch && window.__tawksPushPitch(%@);", lit];
    [wv evaluateJavaScript:js completionHandler:nil];
}

- (void)pushGamepadsJSON:(NSString *)padsJson {
    WKWebView *wv = self.webView;
    if (!wv) return;
    NSString *lit = forma_json_string_literal(padsJson ?: @"[]");
    NSString *js = [NSString stringWithFormat:@"window.__tawksPushGamepads && window.__tawksPushGamepads(%@);", lit];
    [wv evaluateJavaScript:js completionHandler:nil];
}

- (void)close {
    [self setPointerLockedNative:NO notifyJS:NO];
    WKWebView *wv = self.webView;
    if (wv) {
        // Immediately silence WebAudio / HTML5 media and rip out the sandboxed iframe
        // before detaching the WKWebView, because WebKit's WebContent process can keep
        // playing an active AudioContext if we only call stopLoading + removeFromSuperview.
        [wv evaluateJavaScript:
            @"(function(){"
             "  try { window.__tawksPushSound && window.__tawksPushSound(0, true, true); } catch(e){}"
             "  try { var f = document.getElementById('act'); if (f) { f.src = 'about:blank'; f.remove(); } } catch(e){}"
             "})();"
             completionHandler:nil];
        if (@available(macOS 12.0, *)) {
            [wv pauseAllMediaPlaybackWithCompletionHandler:^{}];
            [wv closeAllMediaPresentationsWithCompletionHandler:^{}];
        }
        [wv.configuration.userContentController removeScriptMessageHandlerForName:@"tawksActivity"];
        [wv.configuration.userContentController removeScriptMessageHandlerForName:@"tawksActivityLog"];
        [wv.configuration.userContentController removeScriptMessageHandlerForName:@"tawksPointerLock"];
        [wv.configuration.userContentController removeAllUserScripts];
        wv.navigationDelegate = nil;
        [wv stopLoading];
        [wv loadHTMLString:@"" baseURL:nil];
        wv.hidden = YES;
        [wv removeFromSuperview];
    }
    self.webView = nil;
    self.sessionKey = nil;
    self.hasAppliedFrame = NO;
    self.lastVisible = NO;
    self.lastFrame = NSZeroRect;
}

@end

static void forma_on_main(dispatch_block_t block) {
    if ([NSThread isMainThread]) {
        block();
    } else {
        dispatch_async(dispatch_get_main_queue(), block);
    }
}

void forma_webview_open(
    const char *session_key,
    const char *client_url,
    const char *init_json,
    const char *default_action,
    FormaWebViewMsgCallback on_msg
) {
    NSString *sKey = session_key ? [NSString stringWithUTF8String:session_key] : @"";
    NSString *sUrl = client_url ? [NSString stringWithUTF8String:client_url] : @"";
    NSString *sInit = init_json ? [NSString stringWithUTF8String:init_json] : @"{}";
    NSString *sAct = default_action ? [NSString stringWithUTF8String:default_action] : @"input";
    forma_on_main(^{
        [[FormaActivityHost shared] openSession:sKey clientURL:sUrl initJSON:sInit defaultAction:sAct callback:on_msg];
    });
}

void forma_webview_open_direct(const char *session_key, const char *page_url, FormaWebViewMsgCallback on_msg) {
    NSString *sKey = session_key ? [NSString stringWithUTF8String:session_key] : @"";
    NSString *sUrl = page_url ? [NSString stringWithUTF8String:page_url] : @"";
    forma_on_main(^{
        [[FormaActivityHost shared] openDirectSession:sKey pageURL:sUrl callback:on_msg];
    });
}

void forma_webview_open_popout(
    const char *session_key,
    const char *page_url,
    const char *init_json,
    FormaWebViewMsgCallback on_msg
) {
    NSString *sKey = session_key ? [NSString stringWithUTF8String:session_key] : @"";
    NSString *sUrl = page_url ? [NSString stringWithUTF8String:page_url] : @"";
    NSString *sInit = init_json ? [NSString stringWithUTF8String:init_json] : @"{}";
    forma_on_main(^{
        [[FormaActivityHost shared] openPopoutSession:sKey pageURL:sUrl initJSON:sInit callback:on_msg];
    });
}

void forma_webview_set_frame(float x, float y, float w, float h, int visible) {
    NSRect r = NSMakeRect(x, y, w, h);
    BOOL vis = visible != 0;
    forma_on_main(^{
        [[FormaActivityHost shared] setLogicalFrame:r visible:vis];
    });
}

void forma_webview_push_state(const char *state_json) {
    NSString *sState = state_json ? [NSString stringWithUTF8String:state_json] : @"null";
    forma_on_main(^{
        [[FormaActivityHost shared] pushStateJSON:sState];
    });
}

void forma_webview_push_result(int64_t req_id, int ok, const char *err_utf8) {
    NSString *sErr = err_utf8 ? [NSString stringWithUTF8String:err_utf8] : @"";
    BOOL isOk = ok != 0;
    forma_on_main(^{
        [[FormaActivityHost shared] pushResultId:req_id ok:isOk error:sErr];
    });
}

void forma_webview_push_sound(float volume, int muted) {
    BOOL isMuted = muted != 0;
    forma_on_main(^{
        [[FormaActivityHost shared] pushSoundVolume:volume muted:isMuted];
    });
}

void forma_webview_push_microphone(const char *state) {
    NSString *sState = state ? [NSString stringWithUTF8String:state] : @"off";
    forma_on_main(^{
        [[FormaActivityHost shared] pushMicrophoneState:sState];
    });
}

void forma_webview_push_pitch(const char *samples_json) {
    NSString *sJson = samples_json ? [NSString stringWithUTF8String:samples_json] : @"[]";
    forma_on_main(^{
        [[FormaActivityHost shared] pushPitchJSON:sJson];
    });
}

void forma_webview_push_gamepads(const char *pads_json) {
    NSString *sJson = pads_json ? [NSString stringWithUTF8String:pads_json] : @"[]";
    forma_on_main(^{
        [[FormaActivityHost shared] pushGamepadsJSON:sJson];
    });
}

void forma_webview_close(void) {
    forma_on_main(^{
        [[FormaActivityHost shared] close];
    });
}

int forma_webview_is_open(void) {
    return [FormaActivityHost shared].webView != nil ? 1 : 0;
}

// ── Native macOS File Picker (NSOpenPanel) & Clipboard Image/File Reader (NSPasteboard) ──

typedef void (*FormaFilePickCallback)(uint64_t req_id, const char *paths_utf8);

void forma_open_file_picker(uint64_t req_id, FormaFilePickCallback cb) {
    if (!cb) return;
    forma_on_main(^{
        NSOpenPanel *panel = [NSOpenPanel openPanel];
        panel.canChooseFiles = YES;
        panel.canChooseDirectories = NO;
        panel.allowsMultipleSelection = YES;
        panel.resolvesAliases = YES;
        [panel beginWithCompletionHandler:^(NSModalResponse result) {
            if (result == NSModalResponseOK && panel.URLs.count > 0) {
                NSMutableArray<NSString *> *paths = [NSMutableArray arrayWithCapacity:panel.URLs.count];
                for (NSURL *u in panel.URLs) {
                    if (u.isFileURL && u.path.length > 0) {
                        [paths addObject:u.path];
                    }
                }
                NSString *joined = [paths componentsJoinedByString:@"\n"];
                cb(req_id, [joined UTF8String]);
            } else {
                cb(req_id, "");
            }
        }];
    });
}

int forma_read_clipboard_file(char *out_buf, int out_cap) {
    if (!out_buf || out_cap <= 1) return 0;
    @autoreleasepool {
        NSPasteboard *pb = [NSPasteboard generalPasteboard];
        if (!pb) return 0;

        // 1. Copied file URLs from Finder
        NSArray<NSURL *> *urls = [pb readObjectsForClasses:@[[NSURL class]]
                                                   options:@{ NSPasteboardURLReadingFileURLsOnlyKey: @YES }];
        for (NSURL *u in urls) {
            if (u.isFileURL && u.path.length > 0) {
                BOOL isDir = NO;
                if ([[NSFileManager defaultManager] fileExistsAtPath:u.path isDirectory:&isDir] && !isDir) {
                    const char *utf8 = [u.path UTF8String];
                    if (utf8 && (int)strlen(utf8) < out_cap) {
                        strncpy(out_buf, utf8, (size_t)(out_cap - 1));
                        out_buf[out_cap - 1] = '\0';
                        return 1;
                    }
                }
            }
        }

        // 2. Copied image data (PNG or TIFF screenshots) -> write to temp PNG file
        NSData *pngData = [pb dataForType:NSPasteboardTypePNG];
        if (!pngData || pngData.length == 0) {
            NSData *tiffData = [pb dataForType:NSPasteboardTypeTIFF];
            if (tiffData && tiffData.length > 0) {
                NSBitmapImageRep *rep = [NSBitmapImageRep imageRepWithData:tiffData];
                if (rep) {
                    pngData = [rep representationUsingType:NSBitmapImageFileTypePNG properties:@{}];
                }
            }
        }
        if (pngData && pngData.length > 0) {
            long long ms = (long long)([[NSDate date] timeIntervalSince1970] * 1000.0);
            NSString *tmpPath = [NSTemporaryDirectory()
                stringByAppendingPathComponent:[NSString stringWithFormat:@"tawks-paste-%lld.png", ms]];
            if ([pngData writeToFile:tmpPath atomically:YES]) {
                const char *utf8 = [tmpPath UTF8String];
                if (utf8 && (int)strlen(utf8) < out_cap) {
                    strncpy(out_buf, utf8, (size_t)(out_cap - 1));
                    out_buf[out_cap - 1] = '\0';
                    return 1;
                }
            }
        }
    }
    return 0;
}
