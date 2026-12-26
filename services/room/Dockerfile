FROM python:3.12-slim
WORKDIR /room
COPY requirements.txt .
RUN pip install --no-cache-dir -r requirements.txt && pip check
COPY app.py assistant_api.py ./
COPY static ./static
USER 10001:10001
ENV PYTHONDONTWRITEBYTECODE=1
CMD ["uvicorn","app:app","--host","0.0.0.0","--port","8080","--workers","1","--no-access-log","--ws","websockets","--ws-max-size","32768","--ws-max-queue","8","--no-proxy-headers"]
