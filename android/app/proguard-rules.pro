# The Rust core is reached through JNA, by name: the generated bindings and
# JNA itself must keep their names and members.
-keep class uniffi.** { *; }
-keep class com.sun.jna.** { *; }
-keep class * implements com.sun.jna.** { *; }
-dontwarn java.awt.**

# The certificate checker's Kotlin half is called from Rust, by name.
-keep class org.rustls.platformverifier.** { *; }
