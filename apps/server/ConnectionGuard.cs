using System.Net;
using System.Net.Sockets;
using System.Security.Cryptography;
using System.Text;

/// <summary>Decides who may open a room socket and slows down password guessing.</summary>
sealed class ConnectionGuard(DirectoryOptions directory, IHostEnvironment environment)
{
    private const int MaxFailures = 10;
    private const int MaxTracked = 5000;
    private static readonly TimeSpan Window = TimeSpan.FromMinutes(1);
    private readonly Dictionary<string, (int Count, DateTimeOffset Until)> _failures = [];

    /// <summary>
    /// The visitor's address. Cloudflare Tunnel connects from this PC and names the real visitor in a header;
    /// the header is ignored for direct connections, where anyone could forge it. IPv6 is grouped by household.
    /// </summary>
    public static string? ClientAddress(HttpContext context)
    {
        var remote = context.Connection.RemoteIpAddress;
        if (remote is null) return null;
        if (IPAddress.IsLoopback(remote))
        {
            if (!IPAddress.TryParse(context.Request.Headers["CF-Connecting-IP"].ToString(), out var forwarded)) return null;
            remote = forwarded;
        }
        if (remote.IsIPv4MappedToIPv6) remote = remote.MapToIPv4();
        if (remote.AddressFamily != AddressFamily.InterNetworkV6) return remote.ToString();
        var bytes = remote.GetAddressBytes();
        Array.Clear(bytes, 8, 8);
        return new IPAddress(bytes) + "/64";
    }

    /// <summary>Browsers may connect from the room's own page or from the configured website, not from any page on the web.</summary>
    public bool IsAllowedOrigin(HttpContext context)
    {
        var origin = context.Request.Headers.Origin.ToString();
        if (origin.Length == 0) return true;
        if (!Uri.TryCreate(origin, UriKind.Absolute, out var uri)) return false;
        if (uri.Authority.Equals(context.Request.Host.Value, StringComparison.OrdinalIgnoreCase)) return true;
        if (environment.IsDevelopment() && uri.IsLoopback) return true;
        return directory.Site is { } site && uri.GetLeftPart(UriPartial.Authority).Equals(site.GetLeftPart(UriPartial.Authority), StringComparison.OrdinalIgnoreCase);
    }

    public bool IsLockedOut(string? address)
    {
        if (address is null) return false;
        lock (_failures)
            return _failures.TryGetValue(address, out var entry) && entry.Until > DateTimeOffset.UtcNow && entry.Count >= MaxFailures;
    }

    public void RecordFailure(string? address)
    {
        if (address is null) return;
        var now = DateTimeOffset.UtcNow;
        lock (_failures)
        {
            if (_failures.Count >= MaxTracked)
                foreach (var expired in _failures.Where(item => item.Value.Until <= now).Select(item => item.Key).ToArray()) _failures.Remove(expired);
            if (_failures.Count >= MaxTracked) _failures.Clear();
            _failures[address] = _failures.TryGetValue(address, out var entry) && entry.Until > now ? (entry.Count + 1, entry.Until) : (1, now + Window);
        }
    }

    public static bool SecretEquals(string left, string right) => CryptographicOperations.FixedTimeEquals(
        SHA256.HashData(Encoding.UTF8.GetBytes(left)), SHA256.HashData(Encoding.UTF8.GetBytes(right)));
}

/// <summary>Allows short bursts of clicks but not a script that floods the room.</summary>
sealed class MessageBudget
{
    private const double Capacity = 30, PerSecond = 5;
    private double _tokens = Capacity;
    private long _last = Environment.TickCount64;

    public bool TryTake()
    {
        var now = Environment.TickCount64;
        _tokens = Math.Min(Capacity, _tokens + (now - _last) / 1000d * PerSecond);
        _last = now;
        if (_tokens < 1) return false;
        _tokens--;
        return true;
    }
}
