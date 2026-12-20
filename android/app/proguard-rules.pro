# IPTViewer release build (R8). Most libraries bring their own rules; these are the app's.

# The brain library finds the JNI methods by class and method name (also in
# core/consumer-rules.pro; kept here too so the release APK never depends on one file).
-keep class app.iptviewer.core.NativeBrain {
    native <methods>;
}

# The brain's answers are read with kotlinx.serialization: keep the shapes' serializers.
-keepattributes *Annotation*, InnerClasses, Signature
-keepclassmembers @kotlinx.serialization.Serializable class app.iptviewer.core.** {
    *** Companion;
    kotlinx.serialization.KSerializer serializer(...);
}
-keepclasseswithmembers class app.iptviewer.core.** {
    kotlinx.serialization.KSerializer serializer(...);
}
-keep,includedescriptorclasses class app.iptviewer.core.**$$serializer { *; }

# Stack traces in crash reports keep their line numbers.
-keepattributes SourceFile, LineNumberTable
-renamesourcefileattribute SourceFile
