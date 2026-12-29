# The Linux download has voice but no cameras, and a build from source has both

- **Status:** replaced by [On Linux, cameras use Cisco's ready-made codec, which each person downloads by pressing a button](linux-cameras-with-ciscos-codec.md)
- **Date:** 2026-12-29
- **Decided by:** agent
- **Built:** yes, the program without the codec is tested in calls on GitHub

The user wants voice and cameras to work on Linux and Windows. Which of them is in the public download is the agents' choice.

## What the agent chose

- **Our download for Linux is built without a video codec.** On Linux the cameras use OpenH264, which we would build ourselves, and [we do not publish that](downloads-from-github.md#set-aside). Without this change there could be no download at all once cameras are in the code: the check before the build refuses it.
- **It is a feature of the call program, `openh264`, and it is on by default.** So whoever builds the program from source has cameras without having to know about it. Only the build for the downloads turns it off, and the check looks at the program with exactly the same switch.
- **A missing codec never ends a call.** Whoever turns their camera on reads that it cannot be sent, and whoever wants to see the others reads that their pictures cannot be shown. The voices go on. Before, the window would have stayed black and nobody would have known why.
- **The download for Windows has cameras.** There [Windows brings the codec](windows-calls.md). Until somebody has seen a picture on a real Windows computer, the texts of the download say that it is untested.

## Set aside

- **No cameras in the Windows download either**, so that both are the same: Windows people would lose something that costs us nothing.
- **Hiding the camera's button in the Linux download.** The panel would need to know what each build of the call program can do. The text after pressing it says it too.

## Not built or not tested

- **Cameras in the Linux download.** The codec inside the graphics card could bring them, without OpenH264: [issue 51](https://github.com/jaimeferj/stremiowt-rs/issues/51).
- **A call between the Linux download and a real Windows computer with its camera on.** The test has two programs on one Linux: one with the codec and one without.

## See also

- [Calls](../CALLS.md), [the downloads](downloads-from-github.md)
