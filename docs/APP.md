# The phone app

One app for iPhone and Android, in `mobile/`. It carries a copy of the site's own pages, so a change in `newsmetric/static` reaches the site and both apps. It also carries the [engine](../engine/README.md) and its language model, so it reads the outlets and ranks the news on the phone, without a server. On a phone it adds vibration on touch, the phone's own share menu, and articles that open on top of the app. It is built with [Capacitor](https://capacitorjs.com) 8.

## What it needs

- Node.js 22 or newer
- For iPhone: a Mac with Xcode
- For Android: Java 21 and the Android SDK, either with [Android Studio](https://developer.android.com/studio) or with Homebrew (`openjdk@21` and `android-commandlinetools`)
- [Rust](https://rustup.rs) 1.92 or newer, for the engine. For Android also its NDK: `sdkmanager --install "ndk/29.0.14206865"`
- Python with the packages `onnx` and `onnxruntime`, only to make the small language model

## Try it

1. Install the parts of the app, once.

```bash
cd mobile && npm install
```

2. Make the small language model, once. It starts from the one that the [program](../README.md#run-it) downloads at its first refresh, so run `newsmetric refresh` before this.

```bash
python3 ../engine/shrink_model.py ~/.cache/newsmetric/Qdrant--all-MiniLM-L6-v2-onnx/* ../engine/phone
```

3. Build the engine, once and after every change in `engine/`. `android` or `ios` after the command builds only that one.

```bash
../engine/phone.sh
```

4. For iPhone, this opens Xcode. Press Run there.

```bash
npm run ios
```

For Android, this builds the app, asks which phone or emulator to use, and starts it there.

```bash
npm run android
```

If it cannot find Java or the SDK, say where they are. With Homebrew on an Apple silicon Mac:

```bash
export JAVA_HOME=/opt/homebrew/opt/openjdk@21 ANDROID_HOME=/opt/homebrew/share/android-commandlinetools
```

Run `npm run sync` after every change in `newsmetric/static`.

## The ranking inside the app

The app makes a new ranking when it is opened, or open, and the last one is more than 30 minutes old. It does nothing while it is closed. Votes, opened stories and what the ranking learns stay on the phone.

A phone leaves out what would cost too much memory or traffic: outlets in Spanish, French and Arabic, the comparison with Wikipedia, and the check for under-reported news. A server adds them.

`newsmetric/static/api.js` asks the engine the same questions as a server, through `EnginePlugin` in each app and `engine/src/phone.rs`.

Measured on 2 January 2027, on a Mac with an M4. These are not real phones, which will be slower:

| | Android emulator, 4 cores, 2.5 GB | iPhone 16 Pro simulator |
| --- | --- | --- |
| From the tap to the first ranking, about 2,200 articles | 21 s | 7.5 s |
| A later ranking | 2 to 7 s | 4.5 s |
| of which grouping and scoring | 0.2 s | not measured |
| Most memory used by the app | 530 MB | 235 MB |

The longer of the later rankings includes learning, which happens once a day. On a slow connection, or without one, it can take 20 seconds longer before the app gives up on an outlet.

A first refresh downloads about 2.3 MB and a later one 1.5 MB. The last ranking stays on screen meanwhile. The engine adds about 55 MB to each app. It needs a 64-bit Android phone, and an app with it no longer installs on a 32-bit one. iPhones need iOS 15.1.

## With a server

Start it so that your phone can reach it. Everyone on the same network can then open it too.

```bash
newsmetric serve --host 0.0.0.0
```

Enter its address in the app under Settings, "Where the news comes from". In the iPhone simulator that is `localhost:8000`, in the Android emulator `10.0.2.2:8000`, and on a real phone the address of your computer, such as `192.168.1.5:8000`. Emptying the field makes the phone rank the news itself again.

## For other people

To give everyone the news of your public server, build in its address:

```bash
NEWSMETRIC_SERVER=https://your-site.example npm run sync
```

Before you put it in a store:

- Most outlets do not allow a public service to use their feeds. See [the terms](TERMS.md).
- Use HTTPS, then remove `android:usesCleartextTraffic` from `mobile/android/app/src/main/AndroidManifest.xml`. It is there so that the app can reach a server on your own network.
- A store needs a developer account, a signing key and a privacy notice.
