using System.Diagnostics;
using System.Security.Cryptography;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;

Console.OutputEncoding = Encoding.UTF8;
Console.InputEncoding = Encoding.UTF8;
Console.Title = "Chaos Link — управление и логи";

var root = ReadArgument("--root") ?? Path.GetFullPath(Path.Combine(AppContext.BaseDirectory, "..", ".."));
var runtime = Path.Combine(root, "runtime");
var accessPath = Path.Combine(runtime, "access.json");
var directoryPath = Path.Combine(runtime, "directory.json");
var serverConfigPath = Path.Combine(root, "app", "server", "appsettings.Production.json");
var stopScript = Path.Combine(root, "Stop-ChaosLink.ps1");
var controlScript = Path.Combine(root, "Control-ChaosLink.ps1");
var outputLock = new object();

if (args.Contains("--withdraw")) return await WithdrawAsync();

Directory.CreateDirectory(runtime);
PrintBanner();
PrintAccess();
PrintHelp();

using var cancellation = new CancellationTokenSource();
var logTask = FollowLogsAsync(cancellation.Token);

while (true)
{
    WritePrompt();
    var command = Console.ReadLine()?.Trim().ToLowerInvariant();
    if (string.IsNullOrWhiteSpace(command)) continue;
    switch (command)
    {
        case "help" or "помощь" or "?": PrintHelp(); break;
        case "status" or "статус": await PrintStatusAsync(); break;
        case "info" or "доступ": PrintAccess(); break;
        case "invite" or "ссылка": CopyInvitation(); break;
        case "password" or "пароль": ChangeGuestPassword(); break;
        case "folder" or "папка": Process.Start(new ProcessStartInfo("explorer.exe", root) { UseShellExecute = true }); break;
        case "clear" or "очистить": Console.Clear(); PrintBanner(); break;
        case "restart" or "перезапуск":
            WriteLine("Перезапускаю сервер и игровой агент. HTTPS-туннель останется прежним...", ConsoleColor.Yellow);
            await RunElevatedAsync(controlScript, "-Action", "restart");
            await PrintStatusAsync();
            break;
        case "stop" or "стоп" or "выключить":
            WriteLine("Полностью останавливаю Chaos Link...", ConsoleColor.Yellow);
            StartElevated(stopScript);
            await Task.Delay(750);
            cancellation.Cancel();
            return 0;
        case "exit" or "выход":
            WriteLine("Консоль закрыта. Сервер продолжает работать; для остановки используйте команду stop.", ConsoleColor.Yellow);
            cancellation.Cancel();
            await IgnoreCancellation(logTask);
            return 0;
        default: WriteLine($"Неизвестная команда: {command}. Введите help.", ConsoleColor.Red); break;
    }
}

// Used by the stop script, which ends the server too abruptly for it to say goodbye to the website itself.
async Task<int> WithdrawAsync()
{
    try
    {
        using var site = JsonDocument.Parse(File.ReadAllText(directoryPath));
        var code = ReadProperty(site.RootElement, "Code", "");
        if (code.Length == 0) return 0;
        using var config = JsonDocument.Parse(File.ReadAllText(serverConfigPath));
        var settings = config.RootElement.GetProperty("ChaosLink");
        using var client = new HttpClient { Timeout = TimeSpan.FromSeconds(6) };
        client.DefaultRequestHeaders.UserAgent.ParseAdd("ChaosLink/1.0");
        client.DefaultRequestHeaders.Authorization = new("Bearer", ReadProperty(settings, "DirectorySecret", ""));
        using var response = await client.DeleteAsync(new Uri(new Uri(ReadProperty(settings, "DirectoryUrl", "")), $"api/rooms/{code}"));
        var absent = response.StatusCode == System.Net.HttpStatusCode.NotFound;
        Console.WriteLine(response.IsSuccessStatusCode ? "withdrawn" : absent ? "absent" : $"http_{(int)response.StatusCode}");
        return response.IsSuccessStatusCode || absent ? 0 : 1;
    }
    catch (Exception) { return 1; }
}

string? ReadArgument(string name)
{
    for (var index = 0; index < args.Length - 1; index++)
        if (args[index].Equals(name, StringComparison.OrdinalIgnoreCase)) return args[index + 1];
    return null;
}

void PrintBanner()
{
    WriteLine("============================================================", ConsoleColor.DarkGray);
    WriteLine("  CHAOS LINK — СИСТЕМА ЗАПУЩЕНА", ConsoleColor.Green);
    WriteLine($"  Папка установки: {root}", ConsoleColor.Gray);
    WriteLine("============================================================", ConsoleColor.DarkGray);
}

void PrintHelp()
{
    WriteLine("Команды: invite · password · status · info · restart · stop · folder · clear · help · exit", ConsoleColor.Cyan);
    WriteLine("invite — скопировать ссылку для друзей, password — новый пароль друзей (старые ссылки перестанут работать).", ConsoleColor.DarkGray);
    WriteLine("Логи сервера, агента и туннеля появляются в этом окне автоматически.", ConsoleColor.DarkGray);
}

void PrintAccess()
{
    try
    {
        using var document = JsonDocument.Parse(File.ReadAllText(accessPath));
        var data = document.RootElement;
        WriteLine("Данные для подключения:", ConsoleColor.Cyan);
        var invitation = ReadInvitation();
        WriteLine($"  Ссылка для друзей: {invitation ?? "сайт пока не подтвердил комнату, проверьте позже командой info"}", invitation is null ? ConsoleColor.Yellow : ConsoleColor.Green);
        WriteLine($"  Прямой адрес и админ-панель: {ReadProperty(data, "PublicUrl", "ещё создаётся")}", ConsoleColor.White);
        WriteLine($"  Код комнаты: {ReadProperty(data, "RoomCode", "—")}", ConsoleColor.White);
        WriteLine($"  Пароль друзей: {ReadProperty(data, "ControllerToken", "—")}", ConsoleColor.White);
        WriteLine($"  Пароль администратора: {ReadProperty(data, "AdminToken", "—")}", ConsoleColor.Yellow);
    }
    catch (Exception exception) { WriteLine($"Не удалось прочитать данные доступа: {exception.Message}", ConsoleColor.Red); }
}

// The password goes after '#', so browsers never send it to the website.
string? ReadInvitation()
{
    try
    {
        using var site = JsonDocument.Parse(File.ReadAllText(directoryPath));
        using var access = JsonDocument.Parse(File.ReadAllText(accessPath));
        var link = ReadProperty(site.RootElement, "JoinUrl", "");
        var password = ReadProperty(access.RootElement, "ControllerToken", "");
        return link.Length == 0 || password.Length == 0 ? null : $"{link}&key={Uri.EscapeDataString(password)}";
    }
    catch (Exception exception) when (exception is IOException or JsonException or UnauthorizedAccessException) { return null; }
}

void CopyInvitation()
{
    var invitation = ReadInvitation();
    if (invitation is null) { WriteLine("Комната ещё не зарегистрирована на сайте. Команда info покажет прямой адрес.", ConsoleColor.Yellow); return; }
    WriteLine(invitation, ConsoleColor.Green);
    try
    {
        using var clip = Process.Start(new ProcessStartInfo("clip.exe") { RedirectStandardInput = true, UseShellExecute = false })!;
        clip.StandardInput.Write(invitation);
        clip.StandardInput.Close();
        clip.WaitForExit(3000);
        WriteLine("Ссылка скопирована. Отправьте её друзьям.", ConsoleColor.Cyan);
    }
    catch (Exception exception) { WriteLine($"Скопируйте ссылку вручную: {exception.Message}", ConsoleColor.Yellow); }
}

void ChangeGuestPassword()
{
    try
    {
        var password = RandomNumberGenerator.GetString("ABCDEFGHJKLMNPQRSTUVWXYZ23456789", 8);
        UpdateJson(accessPath, node => node["ControllerToken"] = password);
        // The server watches this file and disconnects current guests as soon as it changes.
        UpdateJson(serverConfigPath, node => node["ChaosLink"]!["ControllerToken"] = password);
        WriteLine("Новый пароль друзей установлен. Старые ссылки больше не работают, гости отключены.", ConsoleColor.Green);
        PrintAccess();
    }
    catch (Exception exception) { WriteLine($"Не удалось сменить пароль: {exception.Message}", ConsoleColor.Red); }
}

static void UpdateJson(string path, Action<JsonNode> change)
{
    var node = JsonNode.Parse(File.ReadAllText(path)) ?? throw new InvalidDataException($"Файл пуст: {path}");
    change(node);
    var temporary = path + ".new";
    File.WriteAllText(temporary, node.ToJsonString(new JsonSerializerOptions { WriteIndented = true }));
    File.Move(temporary, path, true);
}

async Task PrintStatusAsync()
{
    try
    {
        using var client = new HttpClient { Timeout = TimeSpan.FromSeconds(3) };
        using var response = await client.GetAsync("http://127.0.0.1:5075/api/health");
        response.EnsureSuccessStatusCode();
        using var document = JsonDocument.Parse(await response.Content.ReadAsStringAsync());
        var health = document.RootElement;
        var agent = health.TryGetProperty("agentConnected", out var connected) && connected.GetBoolean();
        var controllers = health.TryGetProperty("controllers", out var count) ? count.GetInt32() : 0;
        WriteLine($"Статус: сервер работает · агент {(agent ? "подключён" : "не подключён")} · пользователей: {controllers}", agent ? ConsoleColor.Green : ConsoleColor.Yellow);
    }
    catch { WriteLine("Статус: сервер не отвечает.", ConsoleColor.Red); }
}

async Task FollowLogsAsync(CancellationToken token)
{
    var logs = new Dictionary<string, string>
    {
        [Path.Combine(runtime, "server.out.log")] = "SERVER",
        [Path.Combine(runtime, "server.err.log")] = "SERVER!",
        [Path.Combine(runtime, "agent.out.log")] = "AGENT",
        [Path.Combine(runtime, "agent.err.log")] = "AGENT!",
        [Path.Combine(runtime, "tunnel.err.log")] = "TUNNEL"
    };
    var positions = logs.Keys.ToDictionary(path => path, path => File.Exists(path) ? new FileInfo(path).Length : 0L);
    while (!token.IsCancellationRequested)
    {
        foreach (var (path, label) in logs)
        {
            try
            {
                if (!File.Exists(path)) continue;
                using var stream = new FileStream(path, FileMode.Open, FileAccess.Read, FileShare.ReadWrite | FileShare.Delete);
                if (positions[path] > stream.Length) positions[path] = 0;
                stream.Seek(positions[path], SeekOrigin.Begin);
                using var reader = new StreamReader(stream, Encoding.UTF8, true, 4096, leaveOpen: true);
                while (await reader.ReadLineAsync(token) is { } line)
                    if (!string.IsNullOrWhiteSpace(line)) WriteLine($"[{label}] {line}", ConsoleColor.DarkGray);
                positions[path] = stream.Position;
            }
            catch (OperationCanceledException) { return; }
            catch { }
        }
        try { await Task.Delay(500, token); } catch (OperationCanceledException) { return; }
    }
}

ProcessStartInfo ElevatedStartInfo(string script, params string[] arguments)
{
    if (!File.Exists(script)) throw new FileNotFoundException("Управляющий скрипт не найден", script);
    var start = new ProcessStartInfo { FileName = "powershell.exe", UseShellExecute = true, Verb = "runas", WorkingDirectory = root };
    start.ArgumentList.Add("-NoProfile"); start.ArgumentList.Add("-ExecutionPolicy"); start.ArgumentList.Add("Bypass");
    start.ArgumentList.Add("-File"); start.ArgumentList.Add(script);
    foreach (var argument in arguments) start.ArgumentList.Add(argument);
    return start;
}

void StartElevated(string script, params string[] arguments) => Process.Start(ElevatedStartInfo(script, arguments));

async Task RunElevatedAsync(string script, params string[] arguments)
{
    using var process = Process.Start(ElevatedStartInfo(script, arguments)) ?? throw new InvalidOperationException("Не удалось запустить управляющий скрипт");
    await process.WaitForExitAsync();
}

void WritePrompt()
{
    lock (outputLock) { Console.ForegroundColor = ConsoleColor.Green; Console.Write("chaos-link> "); Console.ResetColor(); }
}

void WriteLine(string message, ConsoleColor color)
{
    lock (outputLock) { Console.ForegroundColor = color; Console.WriteLine(message); Console.ResetColor(); }
}

static string ReadProperty(JsonElement element, string name, string fallback) =>
    element.TryGetProperty(name, out var value) && value.ValueKind == JsonValueKind.String ? value.GetString() ?? fallback : fallback;

static async Task IgnoreCancellation(Task task) { try { await task; } catch (OperationCanceledException) { } }
