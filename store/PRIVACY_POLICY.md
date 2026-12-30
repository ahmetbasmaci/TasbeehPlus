<div dir="rtl">

# سياسة الخصوصية — تسبيح بلس (`TasbeehPlus`)

**آخر تحديث:** `2026-12-30`

تطبيق **تسبيح بلس (`TasbeehPlus`)** مفتوح المصدر ومجاني تماماً (`صدقة جارية`) ومصمم ليعمل **دون اتصال بالإنترنت `100%`**.

## 1. البيانات الصوتية والميكروفون
- تُعالَج جميع الإشارات الصوتية محلياً داخل ذاكرة جهازك فقط باستخدام نماذج ذكاء اصطناعي محلية (`ONNX Runtime / CPU`).
- **لا يُرسل صوتك أو بصمتك الصوتية أو أي نص مسموع إلى أي خادم خارجي مطلقاً.**
- عند الضغط يدوياً على «هذا ليس ذكراً» أو «فاته ذكر»، يُحفظ مقطع التصحيح القصير **محلياً فقط** داخل `%LOCALAPPDATA%\TasbeehPlus\data\feedback` ويمكنك مسحه بالكامل في أي وقت من **الإعدادات ← البيانات والخصوصية**.
- لا نُخزّن كامل نصوص المحادثات اليومية العابرة في قاعدة البيانات، ويُقتصر السجل على الذكر المطابق المختصر فقط.

## 2. البيانات المحلية والنسخ الاحتياطية
- تُحفظ أعداد التسبيح، الأوراد، وبصمة الصوت (اختيارية) محلياً داخل قاعدة بيانات `SQLite` على جهازك (`%LOCALAPPDATA%\TasbeehPlus\data\tasbeehplus.db`).
- لا يتطلب التطبيق إنشاء حساب، ولا يحتوي على إعلانات، ولا أدوات تتبع أو تحليلات خارجية (`Zero Telemetry`).

## 3. التحديثات التلقائية
- إذا كان خيار «تحديث تلقائي» مفعّلاً، يتواصل التطبيق فقط مع مستودع `GitHub Releases` الرسمي لقراءة ملف `latest.json` والتحقق من وجود إصدار جديد موقّع رقمياً (`minisign`)، دون إرسال أي بيانات شخصية عنك أو عن استخدامك.

---

# Privacy Policy — TasbeehPlus (English)

**Last updated:** `2026-12-30`

**TasbeehPlus** is a free, open-source Windows desktop application built to run **100% offline**.

- **Microphone & Audio:** All speech processing and optional voice-profile verification run strictly locally on your CPU. Your audio never leaves your device.
- **No Telemetry / No Ads / No Accounts:** TasbeehPlus collects zero personal data, contains no ads, includes no analytics/tracking SDKs, and requires no login.
- **Local Storage:** Counts, goals, settings, and optional voice profiles are stored locally in `%LOCALAPPDATA%\TasbeehPlus\data\tasbeehplus.db`. Optional feedback audio clips saved when you click a correction button remain strictly local and can be deleted anytime inside **Settings → Data & Privacy**.
- **Updates:** When auto-update is enabled, the app only fetches `latest.json` from the official GitHub Releases page to check for cryptographically signed updates. No user data is transmitted.

</div>
