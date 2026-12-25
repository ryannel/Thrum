package main

import (
	"bufio"
	"context"
	"crypto/tls"
	"crypto/x509"
	"encoding/json"
	"fmt"
	"io"
	"net"
	"net/http"
	"net/netip"
	"os"
	"strings"
	"sync"
	"testing"
	"time"
)

const gameOrigin = "https://game.example"

type answer struct {
	Status  int         `json:"status"`
	Headers http.Header `json:"headers"`
	Body    string      `json:"body"`
}

func response(r *http.Response) (answer, error) {
	defer r.Body.Close()
	body, err := io.ReadAll(r.Body)
	return answer{r.StatusCode, r.Header.Clone(), string(body)}, err
}

type proofKey struct{}
type event struct {
	Side    string  `json:"side"`
	Name    string  `json:"request"`
	Client  string  `json:"client,omitempty"`
	Pending int     `json:"forwarded_for_client,omitempty"`
	Answer  *answer `json:"answer,omitempty"`
}

type witness struct {
	mu     sync.Mutex
	events []event
	active map[string]int
	peak   map[string]int
	ready  chan string
	busy   chan string
	allow  chan struct{}
}

func (w *witness) record(e event) {
	w.mu.Lock()
	defer w.mu.Unlock()
	w.events = append(w.events, e)
}

type testTransport struct {
	base http.RoundTripper
	*witness
}

func (t testTransport) RoundTrip(req *http.Request) (*http.Response, error) {
	name := req.Context().Value(proofKey{}).(string)
	client := req.Header.Get(clientHeader)
	t.mu.Lock()
	t.active[client]++
	count := t.active[client]
	t.peak[client] = max(t.peak[client], count)
	t.events = append(t.events, event{Side: "forward", Name: name, Client: client, Pending: count})
	t.mu.Unlock()
	defer func() {
		t.mu.Lock()
		t.active[client]--
		t.mu.Unlock()
	}()
	if strings.Contains(name, "-held-") {
		req.Body = &heldBody{ReadCloser: req.Body, read: func() {
			// Transport flushes the head before its first read of a streaming body.
			t.record(event{Side: "head-written-body-pending", Name: name, Client: client})
			t.ready <- name
		}}
	}
	res, err := t.base.RoundTrip(req)
	if err != nil {
		return nil, err
	}
	got, err := response(res)
	if err != nil {
		return nil, err
	}
	t.record(event{Side: "upstream", Name: name, Client: client, Answer: &got})
	res.Body = io.NopCloser(strings.NewReader(got.Body))
	return res, nil
}

type heldBody struct {
	io.ReadCloser
	once sync.Once
	read func()
}

func (b *heldBody) Read(out []byte) (int, error) {
	b.once.Do(b.read)
	return b.ReadCloser.Read(out)
}

type gateWriter struct {
	http.ResponseWriter
	name string
	*witness
}

func (w gateWriter) Unwrap() http.ResponseWriter { return w.ResponseWriter }

func (w gateWriter) WriteHeader(status int) {
	if status == http.StatusServiceUnavailable && strings.HasPrefix(w.name, "excess-") {
		w.record(event{Side: "proxy-refusal-pending", Name: w.name})
		w.busy <- w.name
		<-w.allow
	}
	w.ResponseWriter.WriteHeader(status)
}

func TestAHomeNetworkIsOneClient(t *testing.T) {
	at := func(text string) netip.Addr { return network(netip.MustParseAddr(text)) }
	if at("2001:db8:0:1::1") != at("2001:db8:0:1:9:8:7:6") || at("2001:db8:0:1::1") == at("2001:db8:0:2::1") {
		t.Fatal("an IPv6 /64 must count as one client")
	}
	if at("192.0.2.1") == at("192.0.2.2") {
		t.Fatal("each IPv4 address counts by itself")
	}
}

func TestProxyAdmission(t *testing.T) {
	upstream := os.Getenv("PROOF_UPSTREAM")
	if upstream == "" {
		t.Skip("run scripts/match_hosting_proxy.py against the local Linux recipe")
	}
	cert, key := os.Getenv("PROOF_CERT"), os.Getenv("PROOF_KEY")
	root, err := os.ReadFile(os.Getenv("PROOF_CA"))
	if err != nil {
		t.Fatal(err)
	}
	pool := x509.NewCertPool()
	if !pool.AppendCertsFromPEM(root) {
		t.Fatal("proof root CA is not a PEM certificate")
	}
	cfg := settings{upstream: upstream, origins: gameOrigin, perClient: 2}
	server, err := cfg.server()
	if err != nil {
		t.Fatal(err)
	}
	w := &witness{
		active: make(map[string]int), peak: make(map[string]int),
		ready: make(chan string, 5), busy: make(chan string, 2), allow: make(chan struct{}),
	}
	defer func() {
		select {
		case <-w.allow:
		default:
			close(w.allow)
		}
	}()
	handler := server.Handler.(*edge)
	handler.reverse.Transport = testTransport{handler.reverse.Transport, w}
	server.Handler = http.HandlerFunc(func(out http.ResponseWriter, req *http.Request) {
		name := req.Header.Get("X-Proof-Request")
		req.Header.Del("X-Proof-Request")
		handler.ServeHTTP(gateWriter{out, name, w}, req.WithContext(context.WithValue(req.Context(), proofKey{}, name)))
	})
	listener, err := net.Listen("tcp4", "127.0.0.1:0")
	if err != nil {
		t.Fatal(err)
	}
	defer server.Close()
	go server.ServeTLS(listener, cert, key)
	addr := listener.Addr().String()

	direct := func(name, path, body string) answer {
		t.Helper()
		r, err := http.NewRequest(http.MethodPost, upstream+path, strings.NewReader(body))
		if err != nil {
			t.Fatal(err)
		}
		r.Header.Set(clientHeader, "127.0.0.8")
		r.Header.Set("Content-Type", "application/json")
		r.Header.Set("Origin", gameOrigin)
		// Avoid environment proxies and mirror the service's one-request connections.
		c := &http.Client{Timeout: 4 * time.Second, Transport: &http.Transport{DisableKeepAlives: true}}
		res, err := c.Do(r)
		if err != nil {
			t.Fatal(err)
		}
		got, err := response(res)
		if err != nil {
			t.Fatal(err)
		}
		w.record(event{Side: "direct", Name: name, Answer: &got})
		return got
	}
	rule := os.Getenv("PROOF_RULE")
	created := direct("create", "/create", fmt.Sprintf(`{"rule_set":%q}`, rule))
	var live struct{ Code, Ticket string }
	if created.Status != 200 || json.Unmarshal([]byte(created.Body), &live) != nil ||
		live.Ticket == "" || live.Code == "" {
		t.Fatalf("create failed: %+v", created)
	}
	body := fmt.Sprintf(`{"code":%q,"rule_set":%q}`, live.Code, rule)
	check := func(got answer, status int, origin string, body map[string]string) {
		t.Helper()
		var value map[string]string
		err := json.Unmarshal([]byte(got.Body), &value)
		if got.Status != status || got.Headers.Get("Access-Control-Allow-Origin") != origin ||
			(origin == "" && len(got.Headers.Values("Access-Control-Allow-Origin")) != 0) ||
			err != nil || len(value) != len(body) {
			t.Fatalf("unexpected answer: %+v, want %d %q %v", got, status, origin, body)
		}
		for k, v := range body {
			if value[k] != v {
				t.Fatalf("unexpected answer body: %+v, want %v", got, body)
			}
		}
	}
	ticket := map[string]string{"ticket": live.Ticket}
	busy := map[string]string{"reason": "busy"}
	check(direct("original", "/resolve", body), 200, gameOrigin, ticket)

	dial := func(ip string) *tls.Conn {
		t.Helper()
		d := &net.Dialer{LocalAddr: &net.TCPAddr{IP: net.ParseIP(ip)}, Timeout: 4 * time.Second}
		c, err := tls.DialWithDialer(d, "tcp4", addr, &tls.Config{
			RootCAs: pool, ServerName: "localhost", NextProtos: []string{"http/1.1"},
		})
		if err != nil {
			t.Fatal(err)
		}
		t.Cleanup(func() { c.Close() })
		c.SetDeadline(time.Now().Add(5 * time.Second))
		return c
	}
	write := func(c net.Conn, data string) {
		t.Helper()
		if _, err := io.WriteString(c, data); err != nil {
			t.Fatal(err)
		}
	}
	read := func(name string, c net.Conn, method string) answer {
		t.Helper()
		res, err := http.ReadResponse(bufio.NewReader(c), &http.Request{Method: method})
		if err != nil {
			t.Fatalf("%s: %v", name, err)
		}
		got, err := response(res)
		if err != nil {
			t.Fatalf("%s: %v", name, err)
		}
		client, _, _ := net.SplitHostPort(c.LocalAddr().String())
		w.record(event{Side: "https", Name: name, Client: client, Answer: &got})
		return got
	}
	const first, friend, third, fourth = "127.0.0.2", "127.0.0.3", "127.0.0.4", "127.0.0.5"
	head := func(name, method, fields string) string {
		// Every client claims the same address. The edge must ignore this field.
		return fmt.Sprintf("%s /resolve HTTP/1.1\r\nHost: localhost\r\nOrigin: %s\r\n"+
			"Connection: close\r\n%s: 192.0.2.1\r\nX-Proof-Request: %s\r\n%s\r\n",
			method, gameOrigin, clientHeader, name, fields)
	}
	for i, ip := range []string{first, friend, third, fourth} {
		c := dial(ip)
		name := fmt.Sprintf("preflight-%d", i+1)
		write(c, head(name, "OPTIONS", "Access-Control-Request-Method: POST\r\n"+
			"Access-Control-Request-Headers: content-type\r\n"))
		got := read(name, c, "OPTIONS")
		if got.Status != 204 || got.Headers.Get("Access-Control-Allow-Origin") != gameOrigin ||
			!strings.Contains(got.Headers.Get("Access-Control-Allow-Methods"), "POST") ||
			!strings.EqualFold(got.Headers.Get("Access-Control-Allow-Headers"), "content-type") {
			t.Fatalf("preflight: %+v", got)
		}
		c.Close()
	}

	send := func(name, ip string, hold bool) *tls.Conn {
		t.Helper()
		c := dial(ip)
		fields := fmt.Sprintf("Content-Type: application/json\r\nContent-Length: %d\r\n", len(body))
		data := head(name, "POST", fields)
		if !hold {
			data += body
		}
		write(c, data)
		return c
	}
	await := func(ch <-chan string, names ...string) {
		t.Helper()
		left := make(map[string]bool)
		for _, name := range names {
			left[name] = true
		}
		for range names {
			select {
			case name := <-ch:
				if !left[name] {
					t.Fatalf("unexpected proof event %q, waiting for %v", name, left)
				}
				delete(left, name)
			case <-time.After(4 * time.Second):
				t.Fatalf("pending event not seen: %v", left)
			}
		}
	}
	complete := func(name, ip string, status int, origin string, payload map[string]string) {
		t.Helper()
		c := send(name, ip, false)
		defer c.Close()
		check(read(name, c, "POST"), status, origin, payload)
	}
	release := func(sockets []*tls.Conn, names ...string) {
		t.Helper()
		for i, c := range sockets {
			write(c, body)
			check(read(names[i], c, "POST"), 200, gameOrigin, ticket)
			c.Close()
		}
	}

	held := []*tls.Conn{send("shared-held-1", first, true), send("shared-held-2", first, true)}
	await(w.ready, "shared-held-1", "shared-held-2")
	excess := []*tls.Conn{send("excess-1", first, false), send("excess-2", first, false)}
	await(w.busy, "excess-1", "excess-2")
	complete("friend", friend, 200, gameOrigin, ticket)
	close(w.allow)
	for i, c := range excess {
		check(read(fmt.Sprintf("excess-%d", i+1), c, "POST"), 503, gameOrigin, busy)
		c.Close()
	}
	release(held, "shared-held-1", "shared-held-2")

	held = []*tls.Conn{send("total-held-1", first, true), send("total-held-2", friend, true),
		send("total-held-3", third, true)}
	await(w.ready, "total-held-1", "total-held-2", "total-held-3")
	complete("total-busy", fourth, 503, "", busy)
	release(held, "total-held-1", "total-held-2", "total-held-3")
	complete("after-release", fourth, 200, gameOrigin, ticket)

	w.mu.Lock()
	defer w.mu.Unlock()
	wantPeak := map[string]int{first: 2, friend: 1, third: 1, fourth: 1}
	for ip, want := range wantPeak {
		if w.peak[ip] != want {
			t.Fatalf("peak forwarded for %s = %d, want %d", ip, w.peak[ip], want)
		}
	}
	if len(w.peak) != len(wantPeak) {
		t.Fatalf("unrecognized client addresses: %v", w.peak)
	}
	for _, event := range w.events {
		if (event.Side == "forward" || event.Side == "upstream") && strings.HasPrefix(event.Name, "excess-") {
			t.Fatalf("excess request reached the upstream: %+v", event)
		}
	}
	data, err := json.Marshal(struct {
		Peak   map[string]int `json:"peak_forwarded_per_client"`
		Events []event        `json:"events"`
	}{w.peak, w.events})
	if err != nil {
		t.Fatalf("could not encode proof: %v", err)
	}
	fmt.Printf("PROXY-PROOF %s\n", data)
}
