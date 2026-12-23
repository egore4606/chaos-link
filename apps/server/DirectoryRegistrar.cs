using System.Net;
using System.Net.Http.Headers;
using System.Security.Cryptography;
using System.Text;
using System.Text.Json;

/// <summary>Settings for the shared website. Leaving <c>DirectoryUrl</c> empty keeps the room reachable only by its tunnel link.</summary>
sealed class DirectoryOptions(IConfiguration configuration)
{
    public Uri? Site { get; } = Uri.TryCreate(configuration["ChaosLink:DirectoryUrl"], UriKind.Absolute, out var uri)
        && (uri.Scheme == Uri.UriSchemeHttps || uri.IsLoopback) ? uri : null;
    public string Secret { get; } = configuration["ChaosLink:DirectorySecret"] ?? "";
    public string? AccessPath { get; } = configuration["ChaosLink:AccessPath"];
    public bool Enabled => Site is not null && Secret.Length == 64 && !string.IsNullOrWhiteSpace(AccessPath);
    public string StatusPath => Path.Combine(Path.GetDirectoryName(AccessPath!)!, "directory.json");
    // Publishing the hash is safe: registering the tunnel requires the secret itself.
    public string Proof => Convert.ToHexString(SHA256.HashData(Encoding.UTF8.GetBytes("chaos-link-proof:" + Secret))).ToLowerInvariant();
}

/// <summary>Announces the current tunnel to the website, keeps the lease alive and follows tunnel changes.</summary>
sealed class DirectoryRegistrar(DirectoryOptions options, RoomCoordinator rooms, ILogger<DirectoryRegistrar> logger) : BackgroundService
{
    private static readonly TimeSpan Tick = TimeSpan.FromSeconds(1);
    private static readonly int[] RetrySeconds = [2, 3, 5, 10, 20, 30, 60];
    private readonly HttpClient _http = new(new SocketsHttpHandler { AllowAutoRedirect = false, PooledConnectionLifetime = TimeSpan.FromMinutes(5) })
    {
        Timeout = TimeSpan.FromSeconds(15)
    };
    private string? _announced, _code, _lastStatus;

    protected override async Task ExecuteAsync(CancellationToken stoppingToken)
    {
        if (!options.Enabled) return;
        _http.DefaultRequestHeaders.Authorization = new AuthenticationHeaderValue("Bearer", options.Secret);
        _http.DefaultRequestHeaders.UserAgent.ParseAdd("ChaosLink/1.0");
        WriteStatus("waiting", null, null);

        string? target = null;
        var failures = 0;
        var next = DateTimeOffset.MinValue;
        try
        {
            while (!stoppingToken.IsCancellationRequested)
            {
                var tunnel = ReadTunnel();
                if (tunnel != target) { target = tunnel; failures = 0; next = DateTimeOffset.MinValue; }
                if (target is not null && DateTimeOffset.UtcNow >= next)
                {
                    var delay = await AnnounceAsync(target, stoppingToken);
                    failures = delay is null ? failures + 1 : 0;
                    next = DateTimeOffset.UtcNow + (delay ?? TimeSpan.FromSeconds(RetrySeconds[Math.Min(failures, RetrySeconds.Length) - 1]));
                }
                await Task.Delay(Tick, stoppingToken);
            }
        }
        catch (OperationCanceledException) { }
        finally { await WithdrawAsync(); }
    }

    /// <returns>Time until the next heartbeat, or null when the attempt failed.</returns>
    private async Task<TimeSpan?> AnnounceAsync(string tunnel, CancellationToken ct)
    {
        try
        {
            if (_announced == tunnel && _code is not null)
            {
                using var renewal = await _http.PatchAsync(new Uri(options.Site!, $"api/rooms/{_code}"), null, ct);
                if (renewal.IsSuccessStatusCode) return TimeSpan.FromSeconds(45);
                if (renewal.StatusCode is not (HttpStatusCode.NotFound or HttpStatusCode.Unauthorized)) { logger.LogWarning("Website heartbeat failed: {Status}", (int)renewal.StatusCode); return null; }
                _announced = null; // The website restarted or the lease expired: register again right away.
            }

            using var response = await _http.PostAsJsonAsync(new Uri(options.Site!, "api/rooms"), new { tunnelUrl = tunnel, localRoom = rooms.RoomCode }, ct);
            if (!response.IsSuccessStatusCode)
            {
                var error = await ReadErrorAsync(response, ct);
                logger.LogWarning("Website registration failed: {Error}", error);
                WriteStatus("error", null, error);
                return null;
            }
            using var body = JsonDocument.Parse(await response.Content.ReadAsStringAsync(ct));
            _code = body.RootElement.GetProperty("code").GetString();
            _announced = tunnel;
            WriteStatus("registered", body.RootElement.GetProperty("joinUrl").GetString(), null);
            logger.LogInformation("Room registered on the website: {Code}", _code);
            return TimeSpan.FromSeconds(45);
        }
        catch (Exception exception) when (exception is HttpRequestException or JsonException or KeyNotFoundException or InvalidOperationException || exception is OperationCanceledException && !ct.IsCancellationRequested)
        {
            logger.LogWarning("Website is unavailable: {Error}", exception.Message);
            if (_announced != tunnel) WriteStatus("error", null, "website_unavailable");
            return null;
        }
    }

    private static async Task<string> ReadErrorAsync(HttpResponseMessage response, CancellationToken ct)
    {
        try
        {
            using var document = JsonDocument.Parse(await response.Content.ReadAsStringAsync(ct));
            return document.RootElement.GetProperty("error").GetString() ?? $"http_{(int)response.StatusCode}";
        }
        catch (Exception exception) when (exception is JsonException or KeyNotFoundException or InvalidOperationException) { return $"http_{(int)response.StatusCode}"; }
    }

    private async Task WithdrawAsync()
    {
        if (_code is null) return;
        try
        {
            using var timeout = new CancellationTokenSource(TimeSpan.FromSeconds(3));
            using var _ = await _http.DeleteAsync(new Uri(options.Site!, $"api/rooms/{_code}"), timeout.Token);
        }
        catch (Exception exception) when (exception is HttpRequestException or OperationCanceledException) { }
        WriteStatus("stopped", null, null);
    }

    private string? ReadTunnel()
    {
        try
        {
            using var stream = new FileStream(options.AccessPath!, FileMode.Open, FileAccess.Read, FileShare.ReadWrite | FileShare.Delete);
            using var document = JsonDocument.Parse(stream);
            return document.RootElement.TryGetProperty("PublicUrl", out var value) && value.ValueKind == JsonValueKind.String && value.GetString() is { Length: > 0 } url ? url : null;
        }
        // The launcher may be rewriting the file; the next tick reads it again.
        catch (Exception exception) when (exception is IOException or UnauthorizedAccessException or JsonException) { return _announced; }
    }

    private void WriteStatus(string status, string? joinUrl, string? error)
    {
        var json = JsonSerializer.Serialize(new { Status = status, Code = status == "registered" ? _code : null, JoinUrl = joinUrl, Error = error });
        if (json == _lastStatus) return;
        try
        {
            var temporary = options.StatusPath + ".new";
            File.WriteAllText(temporary, json);
            File.Move(temporary, options.StatusPath, true);
            _lastStatus = json;
        }
        catch (Exception exception) when (exception is IOException or UnauthorizedAccessException) { logger.LogWarning("Cannot save website status: {Error}", exception.Message); }
    }

    public override void Dispose() { _http.Dispose(); base.Dispose(); }
}
