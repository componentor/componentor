#!/bin/sh
# Tests the driver for Kubernetes on a small cluster of its own, in one container that is gone afterwards.
#
#   HOSTING_TEST_IMAGE=componentor-server HOSTING_TEST_IMAGE_BEFORE=<the version before> tests/cluster.sh
set -eu
cd "$(dirname "$0")/.."
: "${HOSTING_TEST_IMAGE:?set it to an image of the server}"
: "${HOSTING_TEST_IMAGE_BEFORE:?set it to an image of the version before}"
name="componentor-cluster-$$"
home="$(mktemp -d)"
# A version that ends at once.
broken="componentor-broken-$$:1"
mkdir "$home/backups" "$home/credentials"
chmod 0777 "$home/backups"
clean_up() {
  docker rm --force --volumes "$name" >/dev/null 2>&1 || true
  docker image rm "$broken" >/dev/null 2>&1 || true
  rm -rf "$home"
}
trap clean_up EXIT
trap 'exit 1' INT TERM

docker run --detach --privileged --name "$name" --publish 127.0.0.1::6443 --volume "$home/backups:/backups" \
  --memory 2g "${K3S_IMAGE:-rancher/k3s:v1.34.2-k3s1}" server \
  --disable=traefik,servicelb,metrics-server,coredns --disable-cloud-controller --disable-helm-controller >/dev/null
kubectl() { docker exec --interactive "$name" kubectl "$@"; }
tries=0
until kubectl get serviceaccount default >/dev/null 2>&1; do
  tries=$((tries + 1))
  [ "$tries" -lt 90 ] || { docker logs --tail 30 "$name"; exit 1; }
  sleep 1
done
printf 'FROM %s\nCMD ["no-such-word"]\n' "$HOSTING_TEST_IMAGE" | docker build --quiet --tag "$broken" - >/dev/null
docker save "$HOSTING_TEST_IMAGE" "$HOSTING_TEST_IMAGE_BEFORE" "$broken" | docker exec --interactive "$name" ctr --namespace k8s.io images import - >/dev/null
# With the name that containerd gives an image without a registry.
image="docker.io/library/$HOSTING_TEST_IMAGE"
before="docker.io/library/$HOSTING_TEST_IMAGE_BEFORE"
sed "s|IMAGES|['$image', '$before', 'docker.io/library/$broken']|" tests/cluster.yaml | kubectl apply --filename - >/dev/null
kubectl create token hosting --namespace sites --duration 1h >"$home/credentials/token"
docker exec "$name" cat /var/lib/rancher/k3s/server/tls/server-ca.crt >"$home/credentials/ca.crt"

may() { kubectl auth can-i "$@" --as system:serviceaccount:sites:hosting; }
for no in "get secrets -n sites" "list secrets -n sites" "list ingresses -n sites" "create pods -n sites" "create pods/exec -n sites" \
  "create deployments -n default" "list pods -n kube-system" "get nodes"; do
  # shellcheck disable=SC2086
  if may $no >/dev/null 2>&1; then echo "it may $no"; exit 1; fi
done

# What the cluster must refuse although the program may make deployments.
refused() {
  if answer="$(kubectl apply --as system:serviceaccount:sites:hosting --filename - 2>&1)"; then
    echo "the cluster took: $1"; exit 1
  fi
  case "$answer" in *"$1"*) ;; *) echo "refused for another reason than '$1': $answer"; exit 1 ;; esac
}
# `more` is what the pod has besides its container, and `with` what the container has besides its image.
deployment() {
  cat <<YAML
apiVersion: apps/v1
kind: Deployment
metadata: { name: site-a, namespace: sites, labels: { componentor.com/hosted-site: a } }
spec:
  selector: { matchLabels: { componentor.com/hosted-site: a } }
  template:
    metadata: { labels: { componentor.com/hosted-site: a } }
    spec:
      automountServiceAccountToken: false
      $2
      containers:
        - { name: a, image: "$1", resources: { limits: { cpu: "1", memory: 1Mi } }, $3 }
YAML
}
job() {
  deployment "$image" "restartPolicy: Never
      $1" "$2" | sed -e 's|apps/v1|batch/v1|' -e 's/kind: Deployment/kind: Job/' -e 's/name: site-a,/name: site-a-backup,/' \
    -e '/^  selector:/d'
}
backups='volumes: [{ name: backups, persistentVolumeClaim: { claimName: backups } }]'
deployment evil '' '' | refused 'only the images of a site'
deployment "$image" '' 'command: [sh]' | refused 'runs what its image runs'
deployment "$image" 'volumes: [{ name: a, hostPath: { path: / } }]' '' | refused 'only its own volume'
deployment "$image" 'volumes: [{ name: a, persistentVolumeClaim: { claimName: site-b } }]' '' | refused 'only its own volume'
deployment "$image" 'volumes: [{ name: a, emptyDir: {} }]' '' | refused 'only its own volume'
deployment "$image" "$backups" '' | refused 'only its own volume'
# By another name, which the rule for what is mounted doesn't look for.
job 'volumes: [{ name: a, persistentVolumeClaim: { claimName: backups } }]' '' | refused 'only its own volume'
job "$backups" 'volumeMounts: [{ name: backups, mountPath: /b, subPath: b/backups }]' | refused 'only its own backup'
job "$backups" 'volumeMounts: [{ name: backups, mountPath: /b }]' | refused 'only its own backup'
deployment "$image" '' 'env: [{ name: A, valueFrom: { secretKeyRef: { name: site-b, key: APP_KEY } } }]' | refused 'only its own key'
deployment "$image" 'serviceAccountName: hosting' '' | refused 'has no rights on the cluster'
deployment "$image" '' '' | sed 's/name: site-a,/name: site-b,/' | refused 'has its name'

# `more` is what the Service has besides its port.
service() {
  cat <<YAML
apiVersion: v1
kind: Service
metadata: { name: site-a, namespace: sites, labels: { componentor.com/hosted-site: a } }
spec: { ports: [{ port: 80 }], selector: { componentor.com/hosted-site: $1, componentor.com/part: site }, $2 }
YAML
}
service b '' | refused 'only to its own site'
service a 'externalIPs: [192.0.2.1]' | refused 'only to its own site'
service a 'type: ExternalName, externalName: example.com' | refused 'only to its own site'

# A name, a host, the Service, and one more annotation.
ingress() {
  cat <<YAML
apiVersion: networking.k8s.io/v1
kind: Ingress
metadata:
  name: site-a
  namespace: sites
  labels: { componentor.com/hosted-site: a }
  annotations: { componentor.com/name: "$1", $4 }
spec:
  ingressClassName: example
  rules:
    - host: "$2"
      http: { paths: [{ path: /, pathType: Prefix, backend: { service: { name: $3, port: { name: http } } } }] }
YAML
}
ingress a other.example site-a '' | refused 'only its own address'
ingress a b.sites.example site-a '' | refused 'only its own address'
ingress a '*.sites.example' site-a '' | refused 'only its own address'
ingress a.b a.b.sites.example site-a '' | refused 'only its own address'
ingress a a.sites.example site-b '' | refused 'only to its own site'
ingress a a.sites.example site-a 'example.com/middleware: other' | refused 'only the annotations'
ingress a a.sites.example site-a 'example.com/a: other' | refused 'only the annotations'

port="$(docker port "$name" 6443/tcp | head -n 1 | sed 's/.*://')"
export HOSTING_TEST_IMAGE="$image" HOSTING_TEST_IMAGE_BEFORE="$before" HOSTING_TEST_IMAGE_BROKEN="docker.io/library/$broken"
export HOSTING_TEST_FOLDER="$home/backups" HOSTING_TEST_CREDENTIALS="$home/credentials"
export HOSTING_TEST_CLUSTER="https://127.0.0.1:$port" HOSTING_TEST_CONTAINER="$name"
status=0
cargo test --locked --test life -- --ignored --nocapture kubernetes || status=$?
if [ "$status" -ne 0 ]; then
  kubectl get all,pvc,ingress --namespace sites || true
  kubectl get events --namespace sites | tail -n 20 || true
  kubectl logs --namespace sites --selector componentor.com/hosted-site --all-containers --tail 30 || true
fi
exit "$status"
