package com.stremiowt.android;

import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Paths;

// What Room.java needs from the rest of the original. Nothing here goes to the network.
class T {
    static String t(String fr, String en) { return en; }
    static String f(String fr, String en, Object... args) { return String.format(en, args); }
}
class Telemetry { static void error(String what) { } }
class SyncService { static void log(String line) { } }

// Reads long invites, one per line, with the original's Room.resolve. One line each: input TAB "server room" or "-".
public class InviteAndroid {
    public static void main(String[] files) throws Exception {
        for (String invite : Files.readAllLines(Paths.get(files[0]), StandardCharsets.UTF_8)) {
            String read;
            try {
                String[] target = Room.resolve(invite);
                read = target[0] + " " + target[1];
            } catch (Exception e) {
                read = "-";
            }
            System.out.println(invite + "\t" + read);
        }
    }
}
