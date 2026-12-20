// Readable names for audio and subtitle tracks, the same rules as the TV and the PC
// (samsung/platform/common/tracks.ts). Streams give languages as two- or three-letter codes
// ("ar", "ara", "eng"), often none at all, or "und". The name shown is the language's name,
// else the stream's own title, else "Track 1", "Track 2"; repeated names are numbered
// ("English 1", "English 2"). Pure Kotlin, tested on the PC.
package app.iptviewer.player

/** A track as the stream describes it, before it gets its label. */
data class RawTrack(
    val id: Int,
    val kind: TrackKind,
    val lang: String? = null,
    val title: String? = null,
    val codec: String? = null,
    val selected: Boolean = false,
)

object TrackNames {
    private val NAMES: Map<String, String> = buildMap {
        fun add(name: String, vararg codes: String) = codes.forEach { put(it, name) }
        add("Arabic", "ar", "ara"); add("English", "en", "eng")
        add("French", "fr", "fre", "fra"); add("German", "de", "ger", "deu")
        add("Spanish", "es", "spa"); add("Italian", "it", "ita"); add("Portuguese", "pt", "por")
        add("Dutch", "nl", "dut", "nld"); add("Turkish", "tr", "tur"); add("Russian", "ru", "rus")
        add("Persian", "fa", "per", "fas"); add("Kurdish", "ku", "kur"); add("Hebrew", "he", "heb", "iw")
        add("Hindi", "hi", "hin"); add("Urdu", "ur", "urd"); add("Bengali", "bn", "ben"); add("Punjabi", "pa", "pan")
        add("Tamil", "ta", "tam"); add("Telugu", "te", "tel"); add("Malayalam", "ml", "mal")
        add("Greek", "el", "gre", "ell"); add("Polish", "pl", "pol"); add("Romanian", "ro", "rum", "ron")
        add("Swedish", "sv", "swe"); add("Norwegian", "no", "nor", "nb", "nob"); add("Danish", "da", "dan"); add("Finnish", "fi", "fin")
        add("Chinese", "zh", "chi", "zho"); add("Japanese", "ja", "jpn"); add("Korean", "ko", "kor")
        add("Indonesian", "id", "ind", "in"); add("Malay", "ms", "may", "msa"); add("Thai", "th", "tha")
        add("Vietnamese", "vi", "vie"); add("Somali", "so", "som"); add("Amharic", "am", "amh")
        add("Albanian", "sq", "alb", "sqi"); add("Serbian", "sr", "srp"); add("Croatian", "hr", "hrv")
        add("Bosnian", "bs", "bos"); add("Bulgarian", "bg", "bul"); add("Hungarian", "hu", "hun")
        add("Czech", "cs", "cze", "ces"); add("Ukrainian", "uk", "ukr"); add("Azerbaijani", "az", "aze")
    }

    /** Codes that mean "no language given". */
    private val NONE = setOf("", "und", "unk", "mis", "mul", "zxx", "qaa", "n/a", "none", "unknown")

    private val TECHNICAL_TITLE = Regex("^(audio|text|video|subtitle|application)/", RegexOption.IGNORE_CASE)
    private val NUMBERED = Regex("^Track \\d+$")

    /** The language's name for a code, null for none, or the code in capitals when unknown. */
    fun languageName(code: String?): String? {
        if (code == null) return null
        val c = code.trim().lowercase().replace(Regex("[-_].*$"), "") // "en-US" -> "en"
        if (c in NONE) return null
        NAMES[c]?.let { return it }
        return if (Regex("^[a-z]{2,3}$").matches(c)) c.uppercase() else null
    }

    /** The two-letter code for a language name as the settings write it ("Arabic" -> "ar"), or null. */
    fun codeFor(name: String): String? =
        NAMES.entries.firstOrNull { it.value.equals(name, ignoreCase = true) && it.key.length == 2 }?.key

    /** Whether a track's language is the named one ("Arabic" matches "ar", "ara", "ar-EG"). */
    fun isLanguage(lang: String?, name: String): Boolean = languageName(lang)?.equals(name, ignoreCase = true) == true

    /** Gives every track its label: language name, else title, else "Track N" per kind; repeats numbered. */
    fun label(raw: List<RawTrack>): List<Track> {
        val counter = mutableMapOf<TrackKind, Int>()
        val bases = raw.map { t ->
            val n = (counter[t.kind] ?: 0) + 1
            counter[t.kind] = n
            val title = t.title?.trim()?.takeIf { it.isNotEmpty() && !TECHNICAL_TITLE.containsMatchIn(it) }
            languageName(t.lang) ?: title ?: "Track $n"
        }
        val total = mutableMapOf<Pair<TrackKind, String>, Int>()
        raw.forEachIndexed { i, t -> total.merge(t.kind to bases[i], 1, Int::plus) }
        val seen = mutableMapOf<Pair<TrackKind, String>, Int>()
        return raw.mapIndexed { i, t ->
            val key = t.kind to bases[i]
            var label = bases[i]
            if ((total[key] ?: 0) > 1 && !NUMBERED.matches(label)) {
                val k = (seen[key] ?: 0) + 1
                seen[key] = k
                label = "$label $k"
            }
            Track(id = t.id, kind = t.kind, label = label, lang = t.lang, title = t.title, codec = t.codec, selected = t.selected)
        }
    }

    /** A short codec name for a sample MIME type ("audio/ac3" -> "AC3"), or null. */
    fun codecName(mime: String?): String? = when (mime?.lowercase()) {
        null -> null
        "audio/ac3" -> "AC3"
        "audio/eac3", "audio/eac3-joc" -> "E-AC3"
        "audio/ac4" -> "AC4"
        "audio/mp4a-latm", "audio/aac" -> "AAC"
        "audio/mpeg" -> "MP3"
        "audio/mpeg-l2", "audio/mpeg-l1" -> "MP2"
        "audio/opus" -> "Opus"
        "audio/vorbis" -> "Vorbis"
        "audio/flac" -> "FLAC"
        "audio/vnd.dts", "audio/vnd.dts.hd", "audio/vnd.dts.uhd;profile=p2" -> "DTS"
        "audio/true-hd" -> "TrueHD"
        "audio/raw" -> "PCM"
        "application/x-subrip" -> "SRT"
        "text/x-ssa" -> "SSA"
        "text/vtt" -> "WebVTT"
        "application/ttml+xml" -> "TTML"
        "application/pgs" -> "PGS"
        "application/vobsub" -> "VobSub"
        "application/dvbsubs" -> "DVB"
        "application/cea-608", "application/cea-708" -> "CC"
        "application/x-mp4-vtt", "application/x-quicktime-tx3g" -> "Text"
        "video/hevc" -> "HEVC"
        "video/avc" -> "H.264"
        "video/mpeg2" -> "MPEG-2"
        "video/av01" -> "AV1"
        "video/x-vnd.on2.vp9" -> "VP9"
        else -> null
    }
}
