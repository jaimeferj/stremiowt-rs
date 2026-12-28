// What Microsoft's serializer needs from the rest of .NET Framework, and what .NET Framework did differently from .NET 9.
using System; using System.Globalization; using System.Reflection;

namespace System.Web
{
    static class HttpUtility { public static string JavaScriptStringEncode(string s) => new Util.HttpEncoder().JavaScriptStringEncode(s); }
    static class SR { public const string CollectionCountExceeded_JavaScriptObjectDeserializer = "too many members: {0}"; public static string GetString(string f, params object[] a) => string.Format(f, a); }
    static class SecurityUtils
    {
        public static object FieldInfoGetValue(FieldInfo f, object o) => f.GetValue(o);
        public static object MethodInfoInvoke(MethodInfo m, object o, object[] a) => m.Invoke(o, a);
    }
}

namespace System.Web.Util
{
    partial class HttpEncoder { bool JavaScriptEncodeAmpersand => true; }
    // The documented values of a program that sets none of them.
    static class AppSettings { public const int MaxJsonDeserializerMembers = 1000; public const bool AllowRelaxedUnicodeDecoding = false; }
    static class Debug { public static void Assert(bool ok) { if (!ok) throw new InvalidOperationException("assert"); } }

    static class Doubles
    {
        // "R" in .NET Framework: 15 digits if they read back as the same number, else 17. It writes -0 as 0.
        public static string Write(double d)
        {
            if (d == 0) return "0";
            var s = d.ToString("G15", CultureInfo.InvariantCulture);
            return double.Parse(s, CultureInfo.InvariantCulture) == d || double.IsNaN(d) ? s : d.ToString("G17", CultureInfo.InvariantCulture);
        }
        // Too large for a double: .NET Framework says no, .NET 9 says infinity.
        public static bool TryParse(string s, NumberStyles style, IFormatProvider culture, out double d) =>
            double.TryParse(s, style, culture, out d) && (!double.IsInfinity(d) || s.IndexOf("Infinity", StringComparison.Ordinal) >= 0);
    }
}

namespace System.Web.Resources
{
    static class AtlasWeb
    {
        public const string JSON_ArrayTypeNotSupported = "JSON_ArrayTypeNotSupported {0} {1}";
        public const string JSON_BadEscape = "JSON_BadEscape {0} {1}";
        public const string JSON_CannotConvertObjectToType = "JSON_CannotConvertObjectToType {0} {1}";
        public const string JSON_CannotCreateListType = "JSON_CannotCreateListType {0} {1}";
        public const string JSON_CannotSerializeMemberGeneric = "JSON_CannotSerializeMemberGeneric {0} {1}";
        public const string JSON_CircularReference = "JSON_CircularReference {0} {1}";
        public const string JSON_DepthLimitExceeded = "JSON_DepthLimitExceeded {0} {1}";
        public const string JSON_DeserializerTypeMismatch = "JSON_DeserializerTypeMismatch {0} {1}";
        public const string JSON_DictionaryTypeNotSupported = "JSON_DictionaryTypeNotSupported {0} {1}";
        public const string JSON_ExpectedOpenBrace = "JSON_ExpectedOpenBrace {0} {1}";
        public const string JSON_IllegalPrimitive = "JSON_IllegalPrimitive {0} {1}";
        public const string JSON_InvalidArrayEnd = "JSON_InvalidArrayEnd {0} {1}";
        public const string JSON_InvalidArrayExpectComma = "JSON_InvalidArrayExpectComma {0} {1}";
        public const string JSON_InvalidArrayExtraComma = "JSON_InvalidArrayExtraComma {0} {1}";
        public const string JSON_InvalidArrayStart = "JSON_InvalidArrayStart {0} {1}";
        public const string JSON_InvalidEnumType = "JSON_InvalidEnumType {0} {1}";
        public const string JSON_InvalidMaxJsonLength = "JSON_InvalidMaxJsonLength {0} {1}";
        public const string JSON_InvalidMemberName = "JSON_InvalidMemberName {0} {1}";
        public const string JSON_InvalidObject = "JSON_InvalidObject {0} {1}";
        public const string JSON_InvalidRecursionLimit = "JSON_InvalidRecursionLimit {0} {1}";
        public const string JSON_MaxJsonLengthExceeded = "JSON_MaxJsonLengthExceeded {0} {1}";
        public const string JSON_NoConstructor = "JSON_NoConstructor {0} {1}";
        public const string JSON_StringNotQuoted = "JSON_StringNotQuoted {0} {1}";
        public const string JSON_UnterminatedString = "JSON_UnterminatedString {0} {1}";
        public const string JSON_ValueTypeCannotBeNull = "JSON_ValueTypeCannotBeNull {0} {1}";
    }
}
